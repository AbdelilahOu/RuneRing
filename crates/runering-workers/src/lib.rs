//! Off-UI-thread execution engine, non-destructive save helpers, SQLite Undo log,
//! and built-in Images / Files ring tools for RuneRing.

pub mod ai_packs;
pub mod error;
pub mod runner;
pub mod save;
pub mod tools;
pub mod undo;
pub mod updater;

pub use ai_packs::{AiPackId, AiPackRegistry, AiPackSpec, AiPackStatus};
pub use error::WorkerError;
pub use runner::{JobId, JobOutcome, JobStatus, WorkerPool};
pub use save::{unique_path_in_dir, unique_sibling_path};
pub use tools::ai::{
    PiiKind, PiiMatch, detect_pii_patterns, ocr_document, ocr_document_with_binary,
    remove_background, share_safely,
};
pub use undo::{RevertReport, UndoEntry, UndoId, UndoStore};
pub use updater::{
    ApplyOutcome, DEFAULT_GITHUB_REPO, ReleaseInfo, SemVer, UpdateCheckResult,
    apply_downloaded_binary, check_for_update, download_and_apply_update, expected_asset_name,
    extract_binary_from_archive, is_newer_version, is_package_managed_install,
    parse_github_release_json, parse_sha256_sums, verify_sha256,
};
