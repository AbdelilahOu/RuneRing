use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};

use crate::error::WorkerError;
use crate::undo::UndoId;

/// Unique identifier for an asynchronous worker job.
pub type JobId = u64;

/// Successful result returned by a worker tool execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobOutcome {
    pub summary: String,
    pub primary_output: Option<PathBuf>,
    pub undo_id: Option<UndoId>,
}

/// Lifecycle status reported for a submitted worker job.
#[derive(Debug, Clone, PartialEq)]
pub enum JobStatus {
    Running {
        progress: f32,
    },
    Completed {
        summary: String,
        primary_output: Option<PathBuf>,
        undo_id: Option<UndoId>,
    },
    Failed(String),
}

type JobFn = Box<dyn FnOnce() + Send + 'static>;

/// Bounded background thread pool so file I/O, image processing, and SQLite queries
/// never block the UI thread.
pub struct WorkerPool {
    sender: Option<mpsc::Sender<JobFn>>,
    workers: Vec<JoinHandle<()>>,
    next_id: AtomicU64,
}

impl WorkerPool {
    /// Creates a worker pool with `num_threads` background threads (minimum 1).
    pub fn new(num_threads: usize) -> Self {
        let count = num_threads.max(1);
        let (tx, rx) = mpsc::channel::<JobFn>();
        let rx = Arc::new(Mutex::new(rx));

        let mut workers = Vec::with_capacity(count);
        for idx in 0..count {
            let rx = Arc::clone(&rx);
            let handle = thread::Builder::new()
                .name(format!("runering-worker-{idx}"))
                .spawn(move || loop {
                    let task = {
                        let guard = rx.lock().expect("worker receiver mutex poisoned");
                        guard.recv()
                    };
                    match task {
                        Ok(job) => job(),
                        Err(_) => break,
                    }
                })
                .expect("failed to spawn runering worker thread");
            workers.push(handle);
        }

        Self {
            sender: Some(tx),
            workers,
            next_id: AtomicU64::new(1),
        }
    }

    /// Creates a worker pool sized sensibly for the current machine (clamped to 2..=8).
    pub fn default_pool() -> Self {
        let threads = thread::available_parallelism()
            .map(|n| n.get().clamp(2, 8))
            .unwrap_or(4);
        Self::new(threads)
    }

    /// Submits `work` to execute on a background thread and invokes `on_complete` when done.
    pub fn submit<F, C>(&self, work: F, on_complete: C) -> JobId
    where
        F: FnOnce() -> Result<JobOutcome, WorkerError> + Send + 'static,
        C: FnOnce(JobId, JobStatus) + Send + 'static,
    {
        let job_id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let task: JobFn = Box::new(move || {
            let status = match work() {
                Ok(outcome) => JobStatus::Completed {
                    summary: outcome.summary,
                    primary_output: outcome.primary_output,
                    undo_id: outcome.undo_id,
                },
                Err(err) => JobStatus::Failed(err.to_string()),
            };
            on_complete(job_id, status);
        });

        if let Some(tx) = &self.sender {
            let _ = tx.send(task);
        }

        job_id
    }
}

impl Default for WorkerPool {
    fn default() -> Self {
        Self::default_pool()
    }
}

impl Drop for WorkerPool {
    fn drop(&mut self) {
        self.sender.take();
        for handle in self.workers.drain(..) {
            let _ = handle.join();
        }
    }
}
