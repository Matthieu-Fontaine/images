//! Runs scans in the background for the web interface, one at a time.

use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use serde::Serialize;

use crate::scan::{self, Location, Progress, ScanError, ScanSummary};
use crate::store::Store;

/// What the interface displays about scans.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ScanStatus {
    /// `None` when no scan is running.
    pub progress: Option<Progress>,
    /// How the latest scan ended, since the application started.
    pub last: Option<ScanEnd>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ScanEnd {
    Completed {
        added: usize,
        modified: usize,
        moved: usize,
    },
    Interrupted,
    Failed {
        message: String,
    },
}

pub struct Scanner {
    data_dir: PathBuf,
    status: Arc<Mutex<ScanStatus>>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Scanner {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            data_dir: data_dir.to_owned(),
            status: Arc::default(),
            stop: Arc::default(),
            thread: Mutex::default(),
        }
    }

    pub fn status(&self) -> ScanStatus {
        lock(&self.status).clone()
    }

    pub fn is_running(&self) -> bool {
        lock(&self.status).progress.is_some()
    }

    /// Starts scanning in another thread. Returns `false`, and does nothing, if a
    /// scan is already running.
    pub fn start(&self, root: PathBuf) -> bool {
        {
            let mut status = lock(&self.status);
            if status.progress.is_some() {
                return false;
            }
            // Set here, not in the thread, so that two requests arriving
            // together cannot both start a scan.
            status.progress = Some(Progress::Inventory { found: 0 });
            self.stop.store(false, Ordering::Relaxed);
        }

        let data_dir = self.data_dir.clone();
        let (status, stop) = (Arc::clone(&self.status), Arc::clone(&self.stop));
        let thread = thread::spawn(move || {
            // Without this, a bug would leave the interface waiting for ever.
            let result = panic::catch_unwind(AssertUnwindSafe(|| {
                scan_library(&root, &data_dir, &stop, &status)
            }));
            let end = result.unwrap_or_else(|_| ScanEnd::Failed {
                message: "erreur interne pendant le scan".to_owned(),
            });
            *lock(&status) = ScanStatus {
                progress: None,
                last: Some(end),
            };
        });
        *lock(&self.thread) = Some(thread);
        true
    }

    /// Asks the running scan, if any, to stop. Returns at once.
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Stops the running scan and waits until its results are saved.
    pub fn shut_down(&self) {
        self.request_stop();
        if let Some(thread) = lock(&self.thread).take() {
            // An error would mean a panic, already turned into a failed scan.
            let _ = thread.join();
        }
    }
}

fn scan_library(
    root: &Path,
    data_dir: &Path,
    stop: &AtomicBool,
    status: &Mutex<ScanStatus>,
) -> ScanEnd {
    let mut show = |progress| lock(status).progress = Some(progress);
    let result = Location::new(root, data_dir).and_then(|location| {
        // Its own connection: the interface keeps reading through another one.
        let mut store = Store::open(data_dir)?;
        scan::run(&mut store, &location, stop, &mut show)
    });
    match result {
        Ok(summary) => describe(&summary),
        Err(ScanError::Interrupted) => ScanEnd::Interrupted,
        Err(error) => ScanEnd::Failed {
            message: error.to_string(),
        },
    }
}

fn describe(summary: &ScanSummary) -> ScanEnd {
    if summary.processing.remaining > 0 {
        return ScanEnd::Interrupted;
    }
    let moved = summary.processing.moved;
    ScanEnd::Completed {
        // The inventory first counts moved photos as new. Those left by an
        // interrupted scan are not in its count, hence the saturation.
        added: summary.inventory.new.saturating_sub(moved),
        modified: summary.inventory.modified,
        moved,
    }
}

/// A panic while holding the lock leaves simple values, still usable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::tests::Fixture;
    use crate::test_support::TestPhoto;

    fn wait(scanner: &Scanner) -> ScanEnd {
        if let Some(thread) = lock(&scanner.thread).take() {
            thread.join().unwrap();
        }
        assert!(!scanner.is_running());
        scanner.status().last.unwrap()
    }

    #[test]
    fn scans_in_the_background_and_reports_the_result() {
        let fixture = Fixture::new(&[]);
        fixture
            .library
            .write("a.jpg", &TestPhoto::new(60, 40).jpeg());
        let scanner = Scanner::new(fixture.data.path());

        assert!(scanner.start(fixture.root.clone()));
        let completed = |added, moved| ScanEnd::Completed {
            added,
            modified: 0,
            moved,
        };
        assert_eq!(wait(&scanner), completed(1, 0));

        fixture.library.rename("a.jpg", "b.jpg");
        assert!(scanner.start(fixture.root.clone()));
        assert_eq!(wait(&scanner), completed(0, 1));
    }

    #[test]
    fn unreachable_library_is_reported() {
        let fixture = Fixture::new(&[]);
        let scanner = Scanner::new(fixture.data.path());
        scanner.start(fixture.root.join("unplugged"));
        assert!(matches!(wait(&scanner), ScanEnd::Failed { .. }));
    }

    #[test]
    fn refuses_a_second_scan_and_can_be_shut_down() {
        let fixture = Fixture::new(&[]);
        for index in 0..30 {
            let photo = TestPhoto::new(600 + index, 400).jpeg();
            fixture.library.write(&format!("{index}.jpg"), &photo);
        }
        let scanner = Scanner::new(fixture.data.path());
        assert!(scanner.start(fixture.root.clone()));
        assert!(!scanner.start(fixture.root.clone()));

        scanner.shut_down();
        assert!(!scanner.is_running());
        assert_eq!(scanner.status().last, Some(ScanEnd::Interrupted));
    }
}
