//! Runs the analysis in the background for the web interface.

use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use serde::Serialize;

use super::analysis::{Analysis, AnalysisError, Progress, Summary, analyse};
use super::sources::Sources;
use crate::scan::{Location, Scanner};
use crate::store::Store;

/// What the interface displays about the import.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ImportStatus {
    #[default]
    Idle,
    Analysing {
        progress: Progress,
    },
    /// Waiting for the user to decide.
    Ready {
        summary: Summary,
    },
    Failed {
        message: String,
    },
}

pub struct Importer {
    data_dir: PathBuf,
    /// Lends the library: a scan or a move cannot run at the same time.
    scanner: Arc<Scanner>,
    status: Arc<Mutex<ImportStatus>>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Importer {
    pub fn new(data_dir: &Path, scanner: Arc<Scanner>) -> Self {
        Self {
            data_dir: data_dir.to_owned(),
            scanner,
            status: Arc::default(),
            stop: Arc::default(),
            thread: Mutex::default(),
        }
    }

    pub fn status(&self) -> ImportStatus {
        lock(&self.status).clone()
    }

    /// Starts comparing in another thread. Returns `false`, and does nothing, if
    /// the library is already in use.
    pub fn start_analysis(&self, location: Location, sources: Sources) -> bool {
        let Some(reservation) = self.scanner.reserve() else {
            return false;
        };
        self.stop.store(false, Ordering::Relaxed);
        *lock(&self.status) = ImportStatus::Analysing {
            progress: Progress::Library { found: 0 },
        };

        let data_dir = self.data_dir.clone();
        let (status, stop) = (Arc::clone(&self.status), Arc::clone(&self.stop));
        let thread = thread::spawn(move || {
            let mut show = |progress| *lock(&status) = ImportStatus::Analysing { progress };
            // Without this, a bug would leave the interface waiting for ever.
            let result = panic::catch_unwind(AssertUnwindSafe(|| {
                // Its own connection: the interface keeps reading through another.
                let mut store = Store::open(&data_dir)?;
                analyse(&mut store, &location, &sources, &stop, &mut show)
            }));
            let end = result.map_or_else(
                |_| ImportStatus::Failed {
                    message: "erreur interne pendant l'analyse".to_owned(),
                },
                describe,
            );
            // Released first, but under the lock: whoever sees that the analysis
            // has ended can start something else at once.
            let mut status = lock(&status);
            drop(reservation);
            *status = end;
        });
        *lock(&self.thread) = Some(thread);
        true
    }

    /// Asks the running analysis, if any, to stop. Returns at once.
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Drops a result that no longer applies. The caller must have reserved the
    /// library, so that no analysis is running.
    pub fn forget(&self) {
        *lock(&self.status) = ImportStatus::Idle;
    }

    /// Stops the running analysis and waits for its end.
    pub fn shut_down(&self) {
        self.request_stop();
        if let Some(thread) = lock(&self.thread).take() {
            // An error would mean a panic, already turned into a failure.
            let _ = thread.join();
        }
    }
}

fn describe(result: Result<Analysis, AnalysisError>) -> ImportStatus {
    match result {
        Ok(analysis) => ImportStatus::Ready {
            summary: analysis.summary(),
        },
        Err(AnalysisError::Stopped) => ImportStatus::Idle,
        Err(error) => ImportStatus::Failed {
            message: error.to_string(),
        },
    }
}

/// A panic while holding the lock leaves simple values, still usable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
