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
    detect_pii_patterns, ocr_document, ocr_document_with_binary, remove_background, share_safely,
    PiiKind, PiiMatch,
};
pub use tools::audio_ai::{
    format_srt_subtitles, format_srt_timestamp, join_transcript_words, pcm_f32_le_to_f32,
    pcm_i16_le_to_f32, transcribe_media, transcribe_media_with_ffmpeg,
    transcribe_pcm_with_registry, DictationRecorder, TranscribeOutputMode, TranscriptWord,
};
pub use undo::{RevertReport, UndoEntry, UndoId, UndoStore};
pub use updater::{
    apply_downloaded_binary, check_for_update, download_and_apply_update,
    download_and_apply_update_with_progress, expected_asset_name, extract_binary_from_archive,
    is_newer_version, is_package_managed_install, parse_github_release_json, parse_sha256_sums,
    verify_sha256, ApplyOutcome, ReleaseInfo, SemVer, UpdateCheckResult, DEFAULT_GITHUB_REPO,
};
