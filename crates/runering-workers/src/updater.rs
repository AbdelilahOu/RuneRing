//! Cross-platform automatic update checker and SHA-256 verified self-updater for RuneRing.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::error::WorkerError;

/// Default GitHub repository (`owner/repo`) queried for RuneRing releases.
pub const DEFAULT_GITHUB_REPO: &str = "AbdelilahOu/RuneRing";

/// Expected checksums manifest asset filename published alongside release archives.
pub const CHECKSUMS_ASSET_NAME: &str = "SHA256SUMS.txt";

const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_RELEASE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_TEXT_BYTES: u64 = 2 * 1024 * 1024;

/// Parsed semantic version (`major.minor.patch`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl SemVer {
    /// Parses a version string such as `"0.2.0"`, `"v0.2.0"`, or `"v0.2.1-rc1+build42"`.
    pub fn parse(s: &str) -> Option<Self> {
        let trimmed = s.trim();
        let stripped = trimmed
            .strip_prefix('v')
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);
        let core = stripped.split(['-', '+']).next().unwrap_or("");
        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u64>().ok()?;
        let minor = parts.next()?.parse::<u64>().ok()?;
        let patch = parts.next()?.parse::<u64>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

/// Returns `true` if `latest` parses to a strictly higher [`SemVer`] than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (SemVer::parse(current), SemVer::parse(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Maps `(target_os, target_arch)` to the canonical RuneRing release archive name.
pub fn expected_asset_name(target_os: &str, target_arch: &str) -> Option<&'static str> {
    match (target_os, target_arch) {
        ("linux", "x86_64") => Some("runering-linux-x86_64.tar.gz"),
        ("macos", "aarch64") => Some("runering-macos-arm64.zip"),
        ("windows", "x86_64") => Some("runering-windows-x86_64.zip"),
        _ => None,
    }
}

/// Metadata for a release published on GitHub Releases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag: String,
    pub html_url: String,
    pub asset_name: String,
    pub asset_url: String,
    pub checksums_url: Option<String>,
    pub release_notes: String,
}

/// Result of querying GitHub Releases for a newer version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateCheckResult {
    UpToDate { current: String },
    UpdateAvailable(ReleaseInfo),
}

/// Result of applying a downloaded update binary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApplyOutcome {
    Applied {
        version: String,
        target_exe: PathBuf,
        backup_exe: Option<PathBuf>,
    },
    PackageManaged {
        version: String,
        html_url: String,
        reason: String,
    },
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

/// Parses a GitHub Releases `/releases/latest` JSON payload for the given target platform.
pub fn parse_github_release_json(
    json: &str,
    target_os: &str,
    target_arch: &str,
) -> Result<ReleaseInfo, WorkerError> {
    let expected = expected_asset_name(target_os, target_arch).ok_or_else(|| {
        WorkerError::InvalidInput(format!(
            "Unsupported target platform for auto-update: {target_os}/{target_arch}"
        ))
    })?;

    let release: GitHubRelease = serde_json::from_str(json)?;
    let version = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_owned();
    if SemVer::parse(&version).is_none() {
        return Err(WorkerError::InvalidInput(format!(
            "Invalid release tag version: {}",
            release.tag_name
        )));
    }

    let asset = release
        .assets
        .iter()
        .find(|a| a.name == expected)
        .ok_or_else(|| {
            WorkerError::InvalidInput(format!(
                "Release {} does not contain expected asset `{expected}`",
                release.tag_name
            ))
        })?;

    let checksums_url = release
        .assets
        .iter()
        .find(|a| a.name == CHECKSUMS_ASSET_NAME)
        .map(|a| a.browser_download_url.clone());

    Ok(ReleaseInfo {
        version,
        tag: release.tag_name,
        html_url: release.html_url,
        asset_name: asset.name.clone(),
        asset_url: asset.browser_download_url.clone(),
        checksums_url,
        release_notes: release.body.unwrap_or_default(),
    })
}

/// Parses a standard `sha256sum` manifest (`<hex>  <filename>` or `<hex> *<filename>`)
/// and returns the lowercase 64-char hex digest matching `asset_name`.
pub fn parse_sha256_sums(sums_txt: &str, asset_name: &str) -> Option<String> {
    for raw_line in sums_txt.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        let hex = parts.next()?.trim();
        let rest = parts.next()?.trim();
        let filename = rest
            .strip_prefix('*')
            .unwrap_or(rest)
            .strip_prefix("./")
            .unwrap_or_else(|| rest.strip_prefix('*').unwrap_or(rest));
        let basename = Path::new(filename)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(filename);

        if (filename == asset_name || basename == asset_name)
            && hex.len() == 64
            && hex.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hex.to_ascii_lowercase());
        }
    }
    None
}

/// Computes SHA-256 of `bytes` and verifies it matches `expected_hex` (case-insensitive).
pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> Result<(), WorkerError> {
    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(WorkerError::InvalidInput(format!(
            "Invalid expected SHA-256 hex digest: `{expected_hex}`"
        )));
    }
    let digest = Sha256::digest(bytes);
    let mut actual = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut actual, "{byte:02x}");
    }
    if actual != expected {
        return Err(WorkerError::InvalidInput(format!(
            "SHA-256 mismatch: expected {expected}, got {actual}"
        )));
    }
    Ok(())
}

/// Returns `true` if `exe_path` resides in a system or package-managed directory
/// where RuneRing should not self-overwrite the binary.
pub fn is_package_managed_install(exe_path: &Path) -> bool {
    let Some(parent) = exe_path.parent() else {
        return true;
    };

    #[cfg(unix)]
    {
        if std::env::var_os("APPIMAGE").is_some_and(|v| !v.is_empty()) {
            return true;
        }
        const SYSTEM_PREFIXES: &[&str] = &[
            "/usr/bin",
            "/usr/local/bin",
            "/usr/lib",
            "/opt",
            "/nix/store",
            "/snap",
            "/app/bin",
        ];
        for prefix in SYSTEM_PREFIXES {
            if parent.starts_with(prefix) {
                return true;
            }
        }
    }

    if !parent.exists() {
        return true;
    }

    // Probe writeability with a unique sibling temp file and immediately clean it up.
    let probe_name = format!(".runering-update-probe-{}", std::process::id());
    let probe_path = parent.join(probe_name);
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe_path)
    {
        Ok(file) => {
            drop(file);
            let _ = fs::remove_file(&probe_path);
            false
        }
        Err(_) => true,
    }
}

fn is_runering_binary_name(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|n| n.to_str()),
        Some("runering-app" | "runering-app.exe")
    )
}

/// Extracts `runering-app` (or `runering-app.exe`) from a `.tar.gz` or `.zip` release archive
/// into `dest_path`.
pub fn extract_binary_from_archive(
    archive_bytes: &[u8],
    asset_name: &str,
    dest_path: &Path,
) -> Result<(), WorkerError> {
    let lower = asset_name.to_ascii_lowercase();
    if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        let decoder = GzDecoder::new(Cursor::new(archive_bytes));
        let mut archive = tar::Archive::new(decoder);
        let entries = archive.entries()?;
        for entry_res in entries {
            let mut entry = entry_res?;
            if !entry.header().entry_type().is_file() {
                continue;
            }
            let entry_path = entry.path()?;
            if is_runering_binary_name(&entry_path) {
                let mut out = File::create(dest_path)?;
                io::copy(&mut entry, &mut out)?;
                out.flush()?;
                return Ok(());
            }
        }
        return Err(WorkerError::InvalidInput(format!(
            "Archive `{asset_name}` did not contain `runering-app`"
        )));
    }

    if lower.ends_with(".zip") {
        let mut archive = zip::ZipArchive::new(Cursor::new(archive_bytes))?;
        for idx in 0..archive.len() {
            let mut entry = archive.by_index(idx)?;
            if entry.is_dir() {
                continue;
            }
            let entry_path = Path::new(entry.name());
            if is_runering_binary_name(entry_path) {
                let mut out = File::create(dest_path)?;
                io::copy(&mut entry, &mut out)?;
                out.flush()?;
                return Ok(());
            }
        }
        return Err(WorkerError::InvalidInput(format!(
            "Archive `{asset_name}` did not contain `runering-app` or `runering-app.exe`"
        )));
    }

    Err(WorkerError::InvalidInput(format!(
        "Unsupported archive format for `{asset_name}`"
    )))
}

fn backup_path_for(target_exe: &Path) -> PathBuf {
    let name = target_exe
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("runering-app");
    target_exe.with_file_name(format!("{name}.old"))
}

/// Atomically swaps `new_binary` into `target_exe`, keeping a sibling `.old` backup.
pub fn apply_downloaded_binary(
    new_binary: &Path,
    target_exe: &Path,
) -> Result<ApplyOutcome, WorkerError> {
    let meta = fs::metadata(new_binary).map_err(|err| {
        WorkerError::InvalidInput(format!(
            "Downloaded binary missing at {}: {err}",
            new_binary.display()
        ))
    })?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(WorkerError::InvalidInput(
            "Downloaded binary is empty".to_owned(),
        ));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = meta.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(new_binary, perms)?;
    }

    let backup = backup_path_for(target_exe);
    let had_existing = target_exe.exists();

    if backup.exists() {
        let _ = fs::remove_file(&backup);
    }

    if had_existing {
        fs::rename(target_exe, &backup)?;
    }

    if let Err(err) = fs::rename(new_binary, target_exe) {
        if had_existing {
            let _ = fs::rename(&backup, target_exe);
        }
        return Err(WorkerError::Io(err));
    }

    Ok(ApplyOutcome::Applied {
        version: String::new(),
        target_exe: target_exe.to_path_buf(),
        backup_exe: if had_existing { Some(backup) } else { None },
    })
}

fn build_get_request(
    url: &str,
    user_agent: &str,
    token: Option<&str>,
    timeout: Duration,
) -> ureq::Request {
    let agent = ureq::AgentBuilder::new().timeout(timeout).build();
    let mut req = agent.get(url).set("User-Agent", user_agent);
    if let Some(tok) = token.map(str::trim).filter(|t| !t.is_empty()) {
        req = req.set("Authorization", &format!("Bearer {tok}"));
    }
    req
}

fn read_response_bytes_with_progress<F>(
    resp: ureq::Response,
    limit: u64,
    mut on_progress: F,
) -> Result<Vec<u8>, WorkerError>
where
    F: FnMut(u64, Option<u64>),
{
    let total_bytes = resp
        .header("Content-Length")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|&n| n > 0);
    on_progress(0, total_bytes);

    let mut buf = Vec::with_capacity(total_bytes.map(|n| n.min(limit) as usize).unwrap_or(0));
    let mut reader = resp.into_reader().take(limit + 1);
    let mut chunk = [0u8; 64 * 1024];
    let mut last_reported: u64 = 0;

    loop {
        let n = reader.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        let downloaded = buf.len() as u64;
        if downloaded > limit {
            return Err(WorkerError::InvalidInput(format!(
                "Remote payload exceeded maximum allowed size ({limit} bytes)"
            )));
        }
        if downloaded.saturating_sub(last_reported) >= 128 * 1024
            || total_bytes.is_some_and(|t| downloaded >= t)
        {
            last_reported = downloaded;
            on_progress(downloaded, total_bytes);
        }
    }
    on_progress(buf.len() as u64, total_bytes);
    Ok(buf)
}

fn read_response_bytes(resp: ureq::Response, limit: u64) -> Result<Vec<u8>, WorkerError> {
    read_response_bytes_with_progress(resp, limit, |_, _| {})
}

/// Checks GitHub Releases for a newer version of RuneRing.
pub fn check_for_update(
    repo: &str,
    current_version: &str,
    token: Option<&str>,
) -> Result<UpdateCheckResult, WorkerError> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let user_agent = format!("RuneRing/{current_version}");
    let resp = build_get_request(&url, &user_agent, token, HTTP_TIMEOUT)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|err| WorkerError::InvalidInput(format!("Update check failed: {err}")))?;

    let bytes = read_response_bytes(resp, MAX_TEXT_BYTES)?;
    let body = String::from_utf8(bytes).map_err(|err| {
        WorkerError::InvalidInput(format!("Invalid UTF-8 in release response: {err}"))
    })?;

    let release = parse_github_release_json(&body, std::env::consts::OS, std::env::consts::ARCH)?;
    if is_newer_version(current_version, &release.version) {
        Ok(UpdateCheckResult::UpdateAvailable(release))
    } else {
        Ok(UpdateCheckResult::UpToDate {
            current: current_version.to_owned(),
        })
    }
}

/// Downloads the release archive, verifies SHA-256 against `SHA256SUMS.txt` when available,
/// extracts the binary, and atomically replaces `current_exe`.
pub fn download_and_apply_update(
    release: &ReleaseInfo,
    current_exe: &Path,
    token: Option<&str>,
) -> Result<ApplyOutcome, WorkerError> {
    download_and_apply_update_with_progress(release, current_exe, token, |_, _| {})
}

/// Same as [`download_and_apply_update`], reporting `(downloaded_bytes, total_bytes)`
/// progress while downloading the release archive.
pub fn download_and_apply_update_with_progress<F>(
    release: &ReleaseInfo,
    current_exe: &Path,
    token: Option<&str>,
    on_progress: F,
) -> Result<ApplyOutcome, WorkerError>
where
    F: FnMut(u64, Option<u64>),
{
    if is_package_managed_install(current_exe) {
        return Ok(ApplyOutcome::PackageManaged {
            version: release.version.clone(),
            html_url: release.html_url.clone(),
            reason: format!(
                "{} is managed by the system or read-only",
                current_exe.display()
            ),
        });
    }

    let user_agent = format!("RuneRing/{}", env!("CARGO_PKG_VERSION"));
    let asset_resp = build_get_request(&release.asset_url, &user_agent, token, DOWNLOAD_TIMEOUT)
        .call()
        .map_err(|err| WorkerError::InvalidInput(format!("Failed to download update: {err}")))?;
    let archive_bytes =
        read_response_bytes_with_progress(asset_resp, MAX_RELEASE_BYTES, on_progress)?;

    if let Some(checksums_url) = &release.checksums_url {
        let sums_resp = build_get_request(checksums_url, &user_agent, token, HTTP_TIMEOUT)
            .call()
            .map_err(|err| {
                WorkerError::InvalidInput(format!(
                    "Failed to download {CHECKSUMS_ASSET_NAME}: {err}"
                ))
            })?;
        let sums_bytes = read_response_bytes(sums_resp, MAX_TEXT_BYTES)?;
        let sums_txt = String::from_utf8(sums_bytes).map_err(|err| {
            WorkerError::InvalidInput(format!("Invalid UTF-8 in {CHECKSUMS_ASSET_NAME}: {err}"))
        })?;
        let expected_hash = parse_sha256_sums(&sums_txt, &release.asset_name).ok_or_else(|| {
            WorkerError::InvalidInput(format!(
                "{CHECKSUMS_ASSET_NAME} did not contain an entry for `{}`",
                release.asset_name
            ))
        })?;
        verify_sha256(&archive_bytes, &expected_hash)?;
    }

    let parent = current_exe.parent().ok_or_else(|| {
        WorkerError::InvalidInput(format!(
            "Cannot determine parent directory for {}",
            current_exe.display()
        ))
    })?;
    let staged_path = parent.join(format!(".runering-update-{}.tmp", std::process::id()));

    if let Err(err) = extract_binary_from_archive(&archive_bytes, &release.asset_name, &staged_path)
    {
        let _ = fs::remove_file(&staged_path);
        return Err(err);
    }

    match apply_downloaded_binary(&staged_path, current_exe) {
        Ok(ApplyOutcome::Applied {
            target_exe,
            backup_exe,
            ..
        }) => Ok(ApplyOutcome::Applied {
            version: release.version.clone(),
            target_exe,
            backup_exe,
        }),
        Ok(other) => Ok(other),
        Err(err) => {
            let _ = fs::remove_file(&staged_path);
            Err(err)
        }
    }
}
