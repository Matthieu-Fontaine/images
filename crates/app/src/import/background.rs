//! Runs the analysis, then the copy, in the background for the web interface.

use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use serde::Serialize;

use super::analysis::{
    Analysis, AnalysisError, Ignored, Progress, SourceProblem, Summary, analyse,
};
use super::copy::{CopyProgress, Report, copy_all};
use super::source::Source;
use super::sources::Sources;
use crate::phone::{Phone, Plugged};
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
        /// What was compared: the page may have been opened since.
        sources: Vec<String>,
        summary: Summary,
    },
    Copying {
        progress: CopyProgress,
    },
    /// Finished, or stopped before the end: the report says so.
    Done {
        report: Report,
        /// What the analysis had left out. Repeated here because the user may
        /// now erase the source.
        ignored: Vec<Ignored>,
        problems: Vec<SourceProblem>,
    },
    Failed {
        message: String,
    },
}

/// Where the user wants to import from.
pub enum Chosen {
    Folders(Sources),
    /// Opened by the analysis, since a phone can be long to answer.
    Phone(Plugged),
}

/// What the user is about to confirm.
struct Prepared {
    location: Location,
    sources: Sources,
    analysis: Analysis,
}

#[derive(Default)]
struct State {
    status: ImportStatus,
    /// Present when the status is `Ready`.
    prepared: Option<Prepared>,
}

/// Why a copy does not start.
#[derive(Debug, PartialEq, Eq)]
pub enum NotStarted {
    Busy,
    /// No analysis, or nothing new in it.
    NothingToCopy,
}

pub struct Importer {
    data_dir: PathBuf,
    /// Lends the library: a scan or a move cannot run at the same time.
    scanner: Arc<Scanner>,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Importer {
    pub fn new(data_dir: &Path, scanner: Arc<Scanner>) -> Self {
        Self {
            data_dir: data_dir.to_owned(),
            scanner,
            state: Arc::default(),
            stop: Arc::default(),
            thread: Mutex::default(),
        }
    }

    pub fn status(&self) -> ImportStatus {
        lock(&self.state).status.clone()
    }

    /// Starts comparing in another thread. Returns `false`, and does nothing, if
    /// the library is already in use.
    pub fn start_analysis(&self, location: Location, chosen: Chosen) -> bool {
        let Some(reservation) = self.scanner.reserve() else {
            return false;
        };
        self.stop.store(false, Ordering::Relaxed);
        *lock(&self.state) = State {
            status: ImportStatus::Analysing {
                progress: match chosen {
                    Chosen::Folders(_) => Progress::Library { found: 0 },
                    Chosen::Phone(_) => Progress::Connecting,
                },
            },
            prepared: None,
        };

        let data_dir = self.data_dir.clone();
        let (state, stop) = (Arc::clone(&self.state), Arc::clone(&self.stop));
        let thread = thread::spawn(move || {
            let mut show = |progress| lock(&state).status = ImportStatus::Analysing { progress };
            // Without this, a bug would leave the interface waiting for ever.
            let result = panic::catch_unwind(AssertUnwindSafe(|| {
                // Its own connection: the interface keeps reading through another.
                let mut store = Store::open(&data_dir)?;
                let sources = match chosen {
                    Chosen::Folders(sources) => sources,
                    Chosen::Phone(phone) => {
                        Sources::device(Phone::open(&phone, &data_dir, Arc::clone(&stop))?)
                    }
                };
                let analysis = analyse(&mut store, &location, &sources, &stop, &mut show)?;
                Ok((sources, analysis))
            }));
            let end = match result {
                Ok(Ok((sources, analysis))) => State {
                    status: ImportStatus::Ready {
                        sources: sources.iter().map(Source::shown).collect(),
                        summary: analysis.summary(),
                    },
                    prepared: Some(Prepared {
                        location,
                        sources,
                        analysis,
                    }),
                },
                Ok(Err(AnalysisError::Stopped)) => State::default(),
                // While the phone was being opened.
                Ok(Err(AnalysisError::Phone(_))) if stop.load(Ordering::Relaxed) => {
                    State::default()
                }
                Ok(Err(error)) => failed(error.to_string()),
                Err(_) => failed("erreur interne pendant l'analyse".to_owned()),
            };
            // Released first, but under the lock: whoever sees that the analysis
            // has ended can start something else at once.
            let mut state = lock(&state);
            drop(reservation);
            *state = end;
        });
        *lock(&self.thread) = Some(thread);
        true
    }

    /// Copies what the latest analysis found new, in another thread, then starts
    /// a scan to show it. An analysis serves only once.
    pub fn start_copy(&self) -> Result<(), NotStarted> {
        let reservation = self.scanner.reserve().ok_or(NotStarted::Busy)?;
        let prepared = {
            let mut state = lock(&self.state);
            let prepared = state
                .prepared
                .take_if(|prepared| !prepared.analysis.new.is_empty())
                .ok_or(NotStarted::NothingToCopy)?;
            state.status = ImportStatus::Copying {
                progress: CopyProgress {
                    folder: None,
                    finished: 0,
                    total: prepared.analysis.new.len(),
                    bytes_done: 0,
                    bytes_total: prepared.analysis.summary().bytes_to_copy,
                    file: None,
                    checking: false,
                },
            };
            prepared
        };
        self.stop.store(false, Ordering::Relaxed);

        let (state, stop) = (Arc::clone(&self.state), Arc::clone(&self.stop));
        let scanner = Arc::clone(&self.scanner);
        let thread = thread::spawn(move || {
            let mut show = |progress| lock(&state).status = ImportStatus::Copying { progress };
            let root = prepared.location.root();
            let result = panic::catch_unwind(AssertUnwindSafe(|| {
                copy_all(
                    root,
                    &prepared.sources,
                    &prepared.analysis.new,
                    &stop,
                    &mut show,
                )
            }));
            let end = match result {
                Ok(Ok(report)) => {
                    let Summary {
                        ignored, problems, ..
                    } = prepared.analysis.summary();
                    State {
                        status: ImportStatus::Done {
                            report,
                            ignored,
                            problems,
                        },
                        prepared: None,
                    }
                }
                Ok(Err(error)) => failed(error.to_string()),
                Err(_) => failed("erreur interne pendant la copie".to_owned()),
            };
            // Even after a failure, files may have been copied. The page that
            // sees the end of the copy also sees that a scan has started.
            let mut state = lock(&state);
            scanner.start_reserved(reservation, root.to_owned());
            *state = end;
        });
        *lock(&self.thread) = Some(thread);
        Ok(())
    }

    /// Asks the running analysis or copy, if any, to stop. Returns at once.
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Drops the latest result, because the user has seen it or because it no
    /// longer applies. Changes nothing while something is running.
    pub fn forget(&self) {
        let mut state = lock(&self.state);
        let running = matches!(
            state.status,
            ImportStatus::Analysing { .. } | ImportStatus::Copying { .. }
        );
        if !running {
            *state = State::default();
        }
    }

    /// Stops what is running and waits for its end.
    pub fn shut_down(&self) {
        self.request_stop();
        if let Some(thread) = lock(&self.thread).take() {
            // An error would mean a panic, already turned into a failure.
            let _ = thread.join();
        }
    }
}

fn failed(message: String) -> State {
    State {
        status: ImportStatus::Failed { message },
        prepared: None,
    }
}

/// A panic while holding the lock leaves simple values, still usable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
