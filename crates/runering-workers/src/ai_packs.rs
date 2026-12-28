use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::error::WorkerError;

/// Installation status of a local AI model pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiPackStatus {
    NotInstalled,
    Installed { bytes: u64 },
}

/// Identifiers for optional, modular local AI model packs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AiPackId {
    BackgroundRemoval,
    PdfOcr,
    ShareSafelyPii,
}

/// Metadata describing an optional local AI pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiPackSpec {
    pub id: AiPackId,
    pub name: &'static str,
    pub model_filename: &'static str,
    pub approx_mb: u32,
    pub download_url: &'static str,
}

const CATALOG: &[AiPackSpec] = &[
    AiPackSpec {
        id: AiPackId::BackgroundRemoval,
        name: "Background Removal",
        model_filename: "rmbg-1.4-quantized.onnx",
        approx_mb: 176,
        download_url: "https://models.runering.dev/ai-packs/rmbg-1.4-quantized.onnx",
    },
    AiPackSpec {
        id: AiPackId::PdfOcr,
        name: "PDF & Image OCR",
        model_filename: "ppocr-v4-multilingual.onnx",
        approx_mb: 28,
        download_url: "https://models.runering.dev/ai-packs/ppocr-v4-multilingual.onnx",
    },
    AiPackSpec {
        id: AiPackId::ShareSafelyPii,
        name: "Share Safely (Face & PII)",
        model_filename: "pii-ner-compact.onnx",
        approx_mb: 14,
        download_url: "https://models.runering.dev/ai-packs/pii-ner-compact.onnx",
    },
];

/// Registry for discovering and validating optional local AI model packs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiPackRegistry {
    root_dir: PathBuf,
}

impl Default for AiPackRegistry {
    fn default() -> Self {
        Self::new(default_ai_packs_dir())
    }
}

impl AiPackRegistry {
    /// Creates a registry rooted at `root_dir`.
    pub fn new(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            root_dir: root_dir.into(),
        }
    }

    /// Returns the root directory where AI pack model files are stored.
    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    /// Returns the static catalog of all known modular AI packs.
    pub fn catalog() -> &'static [AiPackSpec] {
        CATALOG
    }

    /// Looks up the specification for `id`.
    pub fn spec(id: AiPackId) -> &'static AiPackSpec {
        CATALOG
            .iter()
            .find(|s| s.id == id)
            .expect("every AiPackId has a catalog entry")
    }

    /// Returns the expected local file path for `id`.
    pub fn model_path(&self, id: AiPackId) -> PathBuf {
        self.root_dir.join(Self::spec(id).model_filename)
    }

    /// Returns `true` if the model file for `id` is present on disk.
    pub fn is_installed(&self, id: AiPackId) -> bool {
        self.model_path(id).is_file()
    }

    /// Returns the installation status and on-disk byte size for `id`.
    pub fn status(&self, id: AiPackId) -> AiPackStatus {
        let path = self.model_path(id);
        match fs::metadata(&path) {
            Ok(meta) if meta.is_file() => AiPackStatus::Installed { bytes: meta.len() },
            _ => AiPackStatus::NotInstalled,
        }
    }

    /// Downloads the model pack for `id` via `ureq` to a temporary file beside
    /// [`Self::model_path`], verifies it is non-empty, and renames it atomically into place.
    ///
    /// Intended to be called off the UI thread.
    pub fn download_pack(&self, id: AiPackId) -> Result<PathBuf, WorkerError> {
        let spec = Self::spec(id);
        let final_path = self.model_path(id);
        fs::create_dir_all(&self.root_dir)?;

        let tmp_name = format!(".{}.download.tmp", spec.model_filename);
        let tmp_path = self.root_dir.join(tmp_name);

        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(180))
            .build();

        let resp = agent
            .get(spec.download_url)
            .set("User-Agent", "RuneRing-AI-Pack-Manager")
            .call()
            .map_err(|err| WorkerError::CommandFailed {
                cmd: format!("download {}", spec.name),
                status: None,
                stderr: err.to_string(),
            })?;

        let write_result: Result<u64, WorkerError> = (|| {
            let mut reader = resp.into_reader();
            let mut file = File::create(&tmp_path)?;
            let bytes = io::copy(&mut reader, &mut file)?;
            file.flush()?;
            Ok(bytes)
        })();

        let bytes = match write_result {
            Ok(n) if n > 0 => n,
            Ok(_) => {
                let _ = fs::remove_file(&tmp_path);
                return Err(WorkerError::InvalidInput(format!(
                    "Downloaded AI pack '{}' was empty",
                    spec.name
                )));
            }
            Err(err) => {
                let _ = fs::remove_file(&tmp_path);
                return Err(err);
            }
        };

        if let Err(err) = fs::rename(&tmp_path, &final_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(WorkerError::Io(err));
        }

        let _ = bytes;
        Ok(final_path)
    }

    /// Removes an installed pack file or directory cleanly.
    /// Returns `Ok(true)` if something was deleted, or `Ok(false)` if not installed.
    pub fn remove_pack(&self, id: AiPackId) -> Result<bool, WorkerError> {
        let path = self.model_path(id);
        if path.is_file() {
            fs::remove_file(&path)?;
            Ok(true)
        } else if path.is_dir() {
            fs::remove_dir_all(&path)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Returns the local model path if installed, or a clear `WorkerError::InvalidInput`
    /// including the pack name and download URL when missing.
    pub fn require_installed(&self, id: AiPackId) -> Result<PathBuf, WorkerError> {
        let spec = Self::spec(id);
        let path = self.model_path(id);
        if path.is_file() {
            Ok(path)
        } else {
            Err(WorkerError::InvalidInput(format!(
                "AI pack '{}' (~{} MB) is not installed at {}. Download it from: {}",
                spec.name,
                spec.approx_mb,
                path.display(),
                spec.download_url
            )))
        }
    }
}

fn default_ai_packs_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("RuneRing")
                    .join("ai-packs");
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.is_empty() {
                return PathBuf::from(appdata).join("RuneRing").join("ai-packs");
            }
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("runering").join("ai-packs");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("runering")
                    .join("ai-packs");
            }
        }
    }
    std::env::temp_dir().join("runering-data").join("ai-packs")
}
