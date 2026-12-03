//! Background worker for scanning and cleaning Unity projects.
//!
//! The UI thread sends [`Work`] items through [`Worker::send`]; dedicated
//! threads run them in order and report back through the [`Event`] receiver
//! returned by [`Worker::spawn`]. Every item carries a `generation` so the UI
//! can discard results from superseded requests.

use crate::cleaner::{CleanOptions, CleanReport, clean_selected_with_progress};
use crate::rules::CleanupTarget;
use crate::scanner::{ProjectScan, ScanOptions, scan_projects};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
    thread,
};

/// A request for the worker thread.
pub enum Work {
    /// Scan `roots` for Unity projects. Stops early when `cancel` is set.
    Scan {
        generation: u64,
        roots: Vec<PathBuf>,
        options: ScanOptions,
        cancel: Arc<AtomicBool>,
    },
    /// Remove `targets` using `options`. Stops early when `cancel` is set.
    Clean {
        generation: u64,
        targets: Vec<CleanupTarget>,
        options: CleanOptions,
        cancel: Arc<AtomicBool>,
    },
}

/// A result or progress report from the worker thread.
pub enum Event {
    /// A directory is being examined during a scan.
    ScanProgress {
        generation: u64,
        current_path: PathBuf,
    },
    /// A scan finished (or failed / was cancelled, reported as `Err`).
    Scanned {
        generation: u64,
        result: Result<Vec<ProjectScan>, String>,
    },
    /// Progress update sent just before a target is removed. `done` is the
    /// **1-based index of the target being started**, not the number of
    /// finished targets, so `done == total` means the last target is still
    /// running.
    CleanProgress {
        generation: u64,
        done: usize,
        total: usize,
        current_path: PathBuf,
    },
    /// A clean finished.
    Cleaned {
        generation: u64,
        report: CleanReport,
    },
}

/// Handle to the background worker threads. Scans run on one thread and
/// cleans on another, so a long scan never delays a clean. Dropping the handle stops both threads once queued work is done.
pub struct Worker {
    scans: async_channel::Sender<Work>,
    actions: async_channel::Sender<Work>,
}

fn run(work: Work, events: &async_channel::Sender<Event>) -> Event {
    match work {
        Work::Scan {
            generation,
            roots,
            options,
            cancel,
        } => {
            let result = scan_projects(&roots, &options, &cancel, |path| {
                let _ = events.try_send(Event::ScanProgress {
                    generation,
                    current_path: path.to_path_buf(),
                });
            })
            .map_err(|error| format!("{error:#}"));
            Event::Scanned { generation, result }
        }
        Work::Clean {
            generation,
            targets,
            options,
            cancel,
        } => {
            let report =
                clean_selected_with_progress(&targets, &options, &cancel, |done, total, path| {
                    let _ = events.try_send(Event::CleanProgress {
                        generation,
                        done,
                        total,
                        current_path: path.to_path_buf(),
                    });
                });
            Event::Cleaned { generation, report }
        }
    }
}

fn spawn_loop(events: async_channel::Sender<Event>) -> async_channel::Sender<Work> {
    let (tx, rx) = async_channel::unbounded::<Work>();
    thread::spawn(move || {
        while let Ok(work) = rx.recv_blocking() {
            if events.try_send(run(work, &events)).is_err() {
                break;
            }
        }
    });
    tx
}

impl Worker {
    /// Starts the worker threads and returns the handle plus the event receiver.
    pub fn spawn() -> (Self, async_channel::Receiver<Event>) {
        let (event_tx, event_rx) = async_channel::unbounded::<Event>();
        let worker = Self {
            scans: spawn_loop(event_tx.clone()),
            actions: spawn_loop(event_tx),
        };
        (worker, event_rx)
    }

    /// Queues `work` on the matching thread. Never blocks; if the thread has
    /// exited the work is dropped.
    pub fn send(&self, work: Work) {
        let queue = match work {
            Work::Scan { .. } => &self.scans,
            Work::Clean { .. } => &self.actions,
        };
        let _ = queue.try_send(work);
    }
}
