//! Off-UI-thread execution engine, non-destructive save helpers, SQLite Undo log,
//! and built-in Images / Files ring tools for RuneRing.

pub mod error;
pub mod runner;
pub mod save;
pub mod tools;
pub mod undo;

pub use error::WorkerError;
pub use runner::{JobId, JobOutcome, JobStatus, WorkerPool};
pub use save::{unique_path_in_dir, unique_sibling_path};
pub use undo::{RevertReport, UndoEntry, UndoId, UndoStore};
