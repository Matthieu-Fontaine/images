//! Runs the analysis in the background for the web interface, one at a time.

use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use photo_core::display_path::display_path;
use serde::Serialize;

use super::analysis::{self, Progress, Report};
use super::{FaceStore, LoadFinder};
use crate::models::ModelError;
use crate::photo_analysis;
use crate::scan::Location;
use crate::store::Store;

/// What the interface displays about the analysis.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AnalysisStatus {
    #[default]
    Idle,
    Running {
        #[serde(flatten)]
        progress: Progress,
        /// 0 while the models are being loaded.
        total: usize,
    },
    /// Putting together the faces that look alike, once all are known.
    Grouping,
    /// Finished, or stopped before the end: the report says so.
    Done {
        report: Report,
    },
    /// The user has to install a file.
    MissingModel {
        file: &'static str,
        folder: String,
    },
    Failed {
        message: String,
    },
}

/// For an error whose message is for the user.
fn failed(error: impl std::fmt::Display) -> AnalysisStatus {
    AnalysisStatus::Failed {
        message: error.to_string(),
    }
}

/// Does not reserve the library: an analysis can take hours, during which the
/// user can still scan and move photos.
pub struct FaceAnalyser {
    data_dir: PathBuf,
    faces_dir: PathBuf,
    load_finder: LoadFinder,
    status: Arc<Mutex<AnalysisStatus>>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl FaceAnalyser {
    /// `faces_dir` is where faces and names are kept.
    pub fn new(data_dir: &Path, faces_dir: &Path, load_finder: LoadFinder) -> Self {
        Self {
            data_dir: data_dir.to_owned(),
            faces_dir: faces_dir.to_owned(),
            load_finder,
            status: Arc::default(),
            stop: Arc::default(),
            thread: Mutex::default(),
        }
    }

    pub fn faces_dir(&self) -> &Path {
        &self.faces_dir
    }

    pub fn status(&self) -> AnalysisStatus {
        lock(&self.status).clone()
    }

    /// Starts in another thread. Returns `false`, and does nothing, if an
    /// analysis is already running.
    pub fn start(&self, location: Location) -> bool {
        // Held until the thread is known, so that `shut_down` cannot miss it.
        let mut current = lock(&self.thread);
        {
            let mut status = lock(&self.status);
            if matches!(
                *status,
                AnalysisStatus::Running { .. } | AnalysisStatus::Grouping
            ) {
                return false;
            }
            *status = AnalysisStatus::Running {
                progress: Progress::default(),
                total: 0,
            };
        }
        self.stop.store(false, Ordering::Relaxed);

        let (data_dir, faces_dir) = (self.data_dir.clone(), self.faces_dir.clone());
        let load_finder = self.load_finder;
        let (status, stop) = (Arc::clone(&self.status), Arc::clone(&self.stop));
        *current = Some(thread::spawn(move || {
            // Without this, a bug would leave the interface waiting for ever.
            let result = panic::catch_unwind(AssertUnwindSafe(|| {
                analyse_library(
                    &location,
                    &data_dir,
                    &faces_dir,
                    load_finder,
                    &stop,
                    &status,
                )
            }));
            *lock(&status) = match result {
                Ok(Ok(report)) => AnalysisStatus::Done { report },
                Ok(Err(failure)) => failure,
                Err(_) => failed("erreur interne pendant l'analyse"),
            };
        }));
        true
    }

    /// Asks the running analysis, if any, to stop. Returns at once.
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Stops the running analysis, waits until its results are saved, and
    /// forgets how it ended: it says nothing about another library.
    pub fn shut_down(&self) {
        let mut current = lock(&self.thread);
        self.request_stop();
        if let Some(thread) = current.take() {
            // An error would mean a panic, already turned into a failure.
            let _ = thread.join();
        }
        *lock(&self.status) = AnalysisStatus::Idle;
    }
}

/// The error is what to display.
fn analyse_library(
    location: &Location,
    data_dir: &Path,
    faces_dir: &Path,
    load_finder: LoadFinder,
    stop: &AtomicBool,
    status: &Mutex<AnalysisStatus>,
) -> Result<Report, AnalysisStatus> {
    // First: without the models, nothing must be written.
    let finder = load_finder().map_err(|error| match error {
        ModelError::Missing { name, folder } => AnalysisStatus::MissingModel {
            file: name,
            folder: display_path(&folder.to_string_lossy()),
        },
        error => failed(error),
    })?;
    // Its own connection: the interface keeps reading through another one.
    let store = Store::open(data_dir).map_err(failed)?;
    let mut faces = FaceStore::open(faces_dir).map_err(failed)?;
    let photos = store.photo_contents(location.root_name()).map_err(failed)?;
    let photos = analysis::remaining(photos, &faces).map_err(failed)?;
    let total = photos.len();
    let mut show = |progress| {
        *lock(status) = AnalysisStatus::Running { progress, total };
    };
    show(Progress::default());
    let mut report = analysis::analyse(
        &store,
        &mut faces,
        location,
        &photos,
        finder.as_ref(),
        photo_analysis::ordinary_workers(),
        stop,
        &mut show,
    )
    .map_err(failed)?;
    // Gives back the memory of the models: the grouping needs some too.
    drop(finder);

    // Asked again even if no photo was left: the last time may have stopped
    // between the two.
    if !report.stopped && faces.has_new_faces().map_err(failed)? {
        *lock(status) = AnalysisStatus::Grouping;
        let complete = analysis::group(&mut faces, stop).map_err(failed)?;
        report.stopped = !complete;
    }
    Ok(report)
}

/// A panic while holding the lock leaves simple values, still usable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
