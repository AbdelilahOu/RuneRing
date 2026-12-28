use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::WorkerError;
use crate::save::{move_path, remove_path_any};

/// Unique identifier for a recorded undo entry in SQLite.
pub type UndoId = u64;

/// Description of filesystem side effects recorded for a single tool execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoEntry {
    pub action: String,
    pub created_outputs: Vec<PathBuf>,
    /// Pairs of `(from, to)` where a file was moved from `from` to `to`.
    /// Reverting moves `to` back to `from`.
    pub moved_pairs: Vec<(PathBuf, PathBuf)>,
}

/// Summary returned after reverting an [`UndoEntry`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RevertReport {
    pub undo_id: UndoId,
    pub deleted_outputs: Vec<PathBuf>,
    /// Pairs of `(from_current, restored_original)` that were moved back.
    pub restored_moves: Vec<(PathBuf, PathBuf)>,
    /// Paths that were already absent on disk when revert ran.
    pub already_missing: Vec<PathBuf>,
}

/// Thread-safe SQLite-backed store for recording and reverting file operations.
pub struct UndoStore {
    conn: Mutex<Connection>,
}

impl UndoStore {
    /// Opens (or creates) a file-backed SQLite undo database at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, WorkerError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        Self::init_with_conn(conn)
    }

    /// Opens an ephemeral in-memory SQLite undo database (useful for tests).
    pub fn open_in_memory() -> Result<Self, WorkerError> {
        let conn = Connection::open_in_memory()?;
        Self::init_with_conn(conn)
    }

    fn init_with_conn(conn: Connection) -> Result<Self, WorkerError> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS undo_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                action TEXT NOT NULL,
                created_outputs TEXT NOT NULL,
                moved_pairs TEXT NOT NULL,
                reverted INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL
            );",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Records a new [`UndoEntry`] and returns its assigned [`UndoId`].
    pub fn record(&self, entry: &UndoEntry) -> Result<UndoId, WorkerError> {
        let created_json = serde_json::to_string(&entry.created_outputs)?;
        let moved_json = serde_json::to_string(&entry.moved_pairs)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        let conn = self.conn.lock().expect("undo store mutex poisoned");
        conn.execute(
            "INSERT INTO undo_log (action, created_outputs, moved_pairs, reverted, created_at)
             VALUES (?1, ?2, ?3, 0, ?4)",
            params![entry.action, created_json, moved_json, now],
        )?;
        Ok(conn.last_insert_rowid() as UndoId)
    }

    /// Fetches the [`UndoEntry`] with the given `id`, or `None` if it does not exist.
    pub fn get(&self, id: UndoId) -> Result<Option<UndoEntry>, WorkerError> {
        let conn = self.conn.lock().expect("undo store mutex poisoned");
        let row: Option<(String, String, String)> = conn
            .query_row(
                "SELECT action, created_outputs, moved_pairs FROM undo_log WHERE id = ?1",
                params![id as i64],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;

        match row {
            Some((action, created_json, moved_json)) => Ok(Some(UndoEntry {
                action,
                created_outputs: serde_json::from_str(&created_json)?,
                moved_pairs: serde_json::from_str(&moved_json)?,
            })),
            None => Ok(None),
        }
    }

    /// Returns whether the undo entry `id` has already been reverted.
    pub fn is_reverted(&self, id: UndoId) -> Result<bool, WorkerError> {
        let conn = self.conn.lock().expect("undo store mutex poisoned");
        let reverted: Option<i64> = conn
            .query_row(
                "SELECT reverted FROM undo_log WHERE id = ?1",
                params![id as i64],
                |r| r.get(0),
            )
            .optional()?;

        match reverted {
            Some(flag) => Ok(flag != 0),
            None => Err(WorkerError::UndoNotFound(id)),
        }
    }

    /// Reverts the filesystem side effects recorded under `id` and marks the entry reverted.
    ///
    /// Missing files are recorded in [`RevertReport::already_missing`] instead of failing.
    pub fn revert(&self, id: UndoId) -> Result<RevertReport, WorkerError> {
        let (entry, reverted) = {
            let conn = self.conn.lock().expect("undo store mutex poisoned");
            let row: Option<(String, String, String, i64)> = conn
                .query_row(
                    "SELECT action, created_outputs, moved_pairs, reverted FROM undo_log WHERE id = ?1",
                    params![id as i64],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;

            match row {
                Some((action, created_json, moved_json, reverted)) => (
                    UndoEntry {
                        action,
                        created_outputs: serde_json::from_str(&created_json)?,
                        moved_pairs: serde_json::from_str(&moved_json)?,
                    },
                    reverted != 0,
                ),
                None => return Err(WorkerError::UndoNotFound(id)),
            }
        };

        if reverted {
            return Err(WorkerError::AlreadyReverted(id));
        }

        let mut report = RevertReport {
            undo_id: id,
            ..Default::default()
        };

        for output in &entry.created_outputs {
            match remove_path_any(output) {
                Ok(()) => report.deleted_outputs.push(output.clone()),
                Err(err) if err.kind() == io::ErrorKind::NotFound => {
                    report.already_missing.push(output.clone());
                }
                Err(err) => return Err(WorkerError::Io(err)),
            }
        }

        for (from, to) in entry.moved_pairs.iter().rev() {
            match fs::symlink_metadata(to) {
                Ok(_) => {
                    move_path(to, from)?;
                    report.restored_moves.push((to.clone(), from.clone()));
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => {
                    report.already_missing.push(to.clone());
                }
                Err(err) => return Err(WorkerError::Io(err)),
            }
        }

        let conn = self.conn.lock().expect("undo store mutex poisoned");
        conn.execute(
            "UPDATE undo_log SET reverted = 1 WHERE id = ?1",
            params![id as i64],
        )?;

        Ok(report)
    }
}
