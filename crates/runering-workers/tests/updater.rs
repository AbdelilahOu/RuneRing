use std::fmt::Write as _;
use std::io::{Cursor, Write as IoWrite};
use std::path::Path;

use flate2::Compression;
use flate2::write::GzEncoder;
use runering_workers::updater::{
    ApplyOutcome, SemVer, apply_downloaded_binary, expected_asset_name,
    extract_binary_from_archive, is_newer_version, is_package_managed_install,
    parse_github_release_json, parse_sha256_sums, verify_sha256,
};
use sha2::{Digest, Sha256};

fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut hex = String::with_capacity(64);
    for b in digest {
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

#[test]
fn semver_parsing_and_comparison() {
    assert_eq!(
        SemVer::parse("v0.2.0"),
        Some(SemVer {
            major: 0,
            minor: 2,
            patch: 0
        })
    );
    assert_eq!(
        SemVer::parse("0.1.0"),
        Some(SemVer {
            major: 0,
            minor: 1,
            patch: 0
        })
    );
    assert_eq!(
        SemVer::parse("v0.1.1-rc1+build.42"),
        Some(SemVer {
            major: 0,
            minor: 1,
            patch: 1
        })
    );
    assert_eq!(SemVer::parse("not-a-version"), None);
    assert_eq!(SemVer::parse("1.2"), None);
    assert_eq!(SemVer::parse("1.2.3.4"), None);

    assert!(is_newer_version("0.1.0", "v0.2.0"));
    assert!(!is_newer_version("0.1.0", "v0.1.0"));
    assert!(!is_newer_version("0.2.0", "v0.1.9"));
    assert!(is_newer_version("0.1.0", "v0.1.1-rc1"));
    assert!(!is_newer_version("0.1.0", "invalid"));
}

#[test]
fn parse_github_release_json_supports_linux_macos_windows_and_checksums() {
    let payload = r#"{
        "tag_name": "v0.2.0",
        "html_url": "https://github.com/AbdelilahOu/RuneRing/releases/tag/v0.2.0",
        "body": "Faster radial bloom and cross-platform auto-updater.",
        "assets": [
            {
                "name": "runering-linux-x86_64.tar.gz",
                "browser_download_url": "https://example.com/runering-linux-x86_64.tar.gz"
            },
            {
                "name": "runering-macos-arm64.zip",
                "browser_download_url": "https://example.com/runering-macos-arm64.zip"
            },
            {
                "name": "runering-windows-x86_64.zip",
                "browser_download_url": "https://example.com/runering-windows-x86_64.zip"
            },
            {
                "name": "SHA256SUMS.txt",
                "browser_download_url": "https://example.com/SHA256SUMS.txt"
            }
        ]
    }"#;

    assert_eq!(
        expected_asset_name("linux", "x86_64"),
        Some("runering-linux-x86_64.tar.gz")
    );
    assert_eq!(
        expected_asset_name("macos", "aarch64"),
        Some("runering-macos-arm64.zip")
    );
    assert_eq!(
        expected_asset_name("windows", "x86_64"),
        Some("runering-windows-x86_64.zip")
    );
    assert_eq!(expected_asset_name("freebsd", "riscv64"), None);

    let linux = parse_github_release_json(payload, "linux", "x86_64").expect("linux release");
    assert_eq!(linux.version, "0.2.0");
    assert_eq!(linux.tag, "v0.2.0");
    assert_eq!(linux.asset_name, "runering-linux-x86_64.tar.gz");
    assert_eq!(
        linux.checksums_url.as_deref(),
        Some("https://example.com/SHA256SUMS.txt")
    );
    assert!(linux.release_notes.contains("auto-updater"));

    let macos = parse_github_release_json(payload, "macos", "aarch64").expect("macos release");
    assert_eq!(macos.asset_name, "runering-macos-arm64.zip");

    let windows =
        parse_github_release_json(payload, "windows", "x86_64").expect("windows release");
    assert_eq!(windows.asset_name, "runering-windows-x86_64.zip");
}

#[test]
fn sha256_sums_parsing_and_verification_rejects_tampered_bytes() {
    let payload = b"synthetic-runering-release-archive-bytes";
    let valid_hex = sha256_hex(payload);
    let upper_hex = valid_hex.to_ascii_uppercase();

    let sums_txt = format!(
        "# RuneRing checksums\n\
         {upper_hex}  runering-linux-x86_64.tar.gz\n\
         {valid_hex} *runering-windows-x86_64.zip\n"
    );

    let parsed_linux =
        parse_sha256_sums(&sums_txt, "runering-linux-x86_64.tar.gz").expect("linux hash");
    assert_eq!(parsed_linux, valid_hex);

    let parsed_win =
        parse_sha256_sums(&sums_txt, "runering-windows-x86_64.zip").expect("windows hash");
    assert_eq!(parsed_win, valid_hex);
    assert_eq!(
        parse_sha256_sums(&sums_txt, "missing-asset.tar.gz"),
        None
    );

    verify_sha256(payload, &upper_hex).expect("valid bytes pass verification");
    let err = verify_sha256(b"tampered-bytes", &valid_hex)
        .expect_err("tampered bytes must fail SHA-256 verification");
    assert!(err.to_string().contains("SHA-256 mismatch"));
}

#[test]
fn extract_binary_from_synthetic_tar_gz_and_zip() {
    let dir = tempfile::tempdir().expect("tempdir");

    // 1. Build a synthetic .tar.gz containing runering-app.
    let tar_gz_bytes = {
        let enc = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = tar::Builder::new(enc);
        let bin_data = b"ELF-fake-linux-runering-binary";
        let mut header = tar::Header::new_gnu();
        header.set_size(bin_data.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        builder
            .append_data(&mut header, "runering-app", &bin_data[..])
            .expect("append tar entry");
        let enc = builder.into_inner().expect("finish tar");
        enc.finish().expect("finish gzip")
    };

    let linux_out = dir.path().join("extracted-linux-bin");
    extract_binary_from_archive(&tar_gz_bytes, "runering-linux-x86_64.tar.gz", &linux_out)
        .expect("extract tar.gz");
    assert_eq!(
        std::fs::read(&linux_out).expect("read extracted linux bin"),
        b"ELF-fake-linux-runering-binary"
    );

    // 2. Build a synthetic .zip containing RuneRing.app/Contents/MacOS/runering-app.
    let mac_zip_bytes = {
        let cursor = Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(cursor);
        let opts = zip::write::SimpleFileOptions::default();
        writer
            .start_file("RuneRing.app/Contents/MacOS/runering-app", opts)
            .expect("start zip entry");
        writer
            .write_all(b"MACHO-fake-macos-runering-binary")
            .expect("write zip entry");
        writer.finish().expect("finish zip").into_inner()
    };

    let mac_out = dir.path().join("extracted-macos-bin");
    extract_binary_from_archive(&mac_zip_bytes, "runering-macos-arm64.zip", &mac_out)
        .expect("extract macos zip");
    assert_eq!(
        std::fs::read(&mac_out).expect("read extracted macos bin"),
        b"MACHO-fake-macos-runering-binary"
    );

    // 3. Build a synthetic .zip containing runering-app.exe.
    let win_zip_bytes = {
        let cursor = Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(cursor);
        let opts = zip::write::SimpleFileOptions::default();
        writer
            .start_file("runering-app.exe", opts)
            .expect("start win zip entry");
        writer
            .write_all(b"PE-fake-windows-runering-binary")
            .expect("write win zip entry");
        writer.finish().expect("finish win zip").into_inner()
    };

    let win_out = dir.path().join("extracted-win-bin.exe");
    extract_binary_from_archive(&win_zip_bytes, "runering-windows-x86_64.zip", &win_out)
        .expect("extract windows zip");
    assert_eq!(
        std::fs::read(&win_out).expect("read extracted win bin"),
        b"PE-fake-windows-runering-binary"
    );
}

#[test]
fn apply_downloaded_binary_swaps_atomically_and_detects_package_managed_paths() {
    let dir = tempfile::tempdir().expect("tempdir");
    let target = dir.path().join("runering-app");
    let staged = dir.path().join(".runering-update.tmp");

    std::fs::write(&target, b"old-version-binary").expect("write old target");
    std::fs::write(&staged, b"new-version-binary").expect("write staged new binary");

    assert!(
        !is_package_managed_install(&target),
        "user-writable tempdir should not be treated as package-managed"
    );

    let outcome = apply_downloaded_binary(&staged, &target).expect("atomic swap");
    let ApplyOutcome::Applied {
        target_exe,
        backup_exe,
        ..
    } = outcome
    else {
        panic!("expected Applied outcome, got {outcome:?}");
    };
    assert_eq!(target_exe, target);
    let backup = backup_exe.expect("backup path created");
    assert_eq!(
        std::fs::read(&target).expect("read swapped target"),
        b"new-version-binary"
    );
    assert_eq!(
        std::fs::read(&backup).expect("read backup"),
        b"old-version-binary"
    );
    assert!(!staged.exists(), "staged temp file should be moved");

    // Empty binary is rejected before touching target.
    let empty_staged = dir.path().join(".empty.tmp");
    std::fs::write(&empty_staged, b"").expect("write empty");
    assert!(apply_downloaded_binary(&empty_staged, &target).is_err());
    assert_eq!(
        std::fs::read(&target).expect("target intact"),
        b"new-version-binary"
    );

    // System package-managed path is detected cleanly.
    assert!(is_package_managed_install(Path::new("/usr/bin/runering-app")));
}
