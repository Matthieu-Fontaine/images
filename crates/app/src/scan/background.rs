//! Runs scans in the background for the web interface, one at a time.

use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use photo_core::inventory::JOURNAL_FOLDER;
use serde::Serialize;

use crate::arrange;
use crate::ffmpeg::VideoReader;
use crate::import;
use crate::scan::processing::ProcessingSummary;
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
        photos: Changes,
        videos: Changes,
        /// Videos without a date or a thumbnail, for want of FFmpeg.
        without_ffmpeg: usize,
    },
    Interrupted,
    Failed {
        message: String,
    },
}

/// What a scan brought, for one kind of files. Those that could not be read or
/// decoded are listed as problems instead.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Changes {
    pub added: usize,
    pub modified: usize,
    pub moved: usize,
}

impl From<&ProcessingSummary> for Changes {
    fn from(summary: &ProcessingSummary) -> Self {
        // Counted from what was read, not from the inventory: a scan that
        // completes an interrupted one finds nothing new, but adds the rest.
        Self {
            added: summary.done - summary.modified - summary.moved,
            modified: summary.modified,
            moved: summary.moved,
        }
    }
}

/// Finds FFmpeg, if it is installed.
pub type FindReader = fn() -> Option<Box<dyn VideoReader>>;

pub struct Scanner {
    data_dir: PathBuf,
    /// Called at each scan: installing FFmpeg requires no restart.
    find_reader: FindReader,
    status: Arc<Mutex<ScanStatus>>,
    stop: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

/// Exclusive use of the library, by a scan or by an operation that moves photos:
/// a scan that sees half of an operation would record nonsense. Released when
/// the value is dropped, even after an error or a panic.
pub struct Reservation(Arc<AtomicBool>);

impl Drop for Reservation {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Scanner {
    pub fn new(data_dir: &Path, find_reader: FindReader) -> Self {
        Self {
            data_dir: data_dir.to_owned(),
            find_reader,
            status: Arc::default(),
            stop: Arc::default(),
            busy: Arc::default(),
            thread: Mutex::default(),
        }
    }

    pub fn status(&self) -> ScanStatus {
        lock(&self.status).clone()
    }

    #[cfg(test)]
    pub fn is_running(&self) -> bool {
        lock(&self.status).progress.is_some()
    }

    /// `None` if a scan or another operation is using the library.
    pub fn reserve(&self) -> Option<Reservation> {
        // "swap" writes and reads in one step: of two requests arriving
        // together, only one can find the value still false.
        let already_busy = self.busy.swap(true, Ordering::AcqRel);
        (!already_busy).then(|| Reservation(Arc::clone(&self.busy)))
    }

    /// Starts scanning in another thread. Returns `false`, and does nothing, if
    /// the library is already in use.
    pub fn start(&self, root: PathBuf) -> bool {
        match self.reserve() {
            Some(reservation) => {
                self.start_reserved(reservation, root);
                true
            }
            None => false,
        }
    }

    /// Same, for an operation that needs a scan just after it: nothing can take
    /// the library in between.
    pub fn start_reserved(&self, reservation: Reservation, root: PathBuf) {
        lock(&self.status).progress = Some(Progress::Inventory { found: 0 });
        self.stop.store(false, Ordering::Relaxed);

        let (data_dir, find_reader) = (self.data_dir.clone(), self.find_reader);
        let (status, stop) = (Arc::clone(&self.status), Arc::clone(&self.stop));
        let thread = thread::spawn(move || {
            // Without this, a bug would leave the interface waiting for ever.
            let result = panic::catch_unwind(AssertUnwindSafe(|| {
                scan_library(&root, &data_dir, find_reader, &stop, &status)
            }));
            let end = result.unwrap_or_else(|_| ScanEnd::Failed {
                message: "erreur interne pendant le scan".to_owned(),
            });
            // Released first, but under the lock: whoever sees that the scan has
            // ended can start something else at once.
            let mut status = lock(&status);
            drop(reservation);
            *status = ScanStatus {
                progress: None,
                last: Some(end),
            };
        });
        *lock(&self.thread) = Some(thread);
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
    find_reader: FindReader,
    stop: &AtomicBool,
    status: &Mutex<ScanStatus>,
) -> ScanEnd {
    let mut show = |progress| lock(status).progress = Some(progress);
    let result = Location::new(root, data_dir).and_then(|location| {
        // Its own connection: the interface keeps reading through another one.
        let mut store = Store::open(data_dir)?;
        let reader = find_reader();
        let summary = scan::run(&mut store, &location, reader.as_deref(), stop, &mut show)?;
        // The scan has found the photos wherever they are. This only completes
        // the journal, so an error is reported without failing the scan.
        let recovered = arrange::recover(root)
            .map_err(|error| error.to_string())
            .and_then(|_| import::recover(root).map_err(|error| error.to_string()));
        if let Err(error) = recovered {
            store.save_issue(location.root_name(), JOURNAL_FOLDER, &error)?;
        }
        Ok(summary)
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
    if summary.is_partial() {
        return ScanEnd::Interrupted;
    }
    ScanEnd::Completed {
        photos: (&summary.processing).into(),
        videos: (&summary.videos).into(),
        without_ffmpeg: summary.without_ffmpeg,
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
        let scanner = Scanner::new(fixture.data.path(), || None);

        assert!(scanner.start(fixture.root.clone()));
        let photos = |added, modified, moved| ScanEnd::Completed {
            photos: Changes {
                added,
                modified,
                moved,
            },
            videos: Changes::default(),
            without_ffmpeg: 0,
        };
        assert_eq!(wait(&scanner), photos(1, 0, 0));

        fixture.library.rename("a.jpg", "b.jpg");
        assert!(scanner.start(fixture.root.clone()));
        assert_eq!(wait(&scanner), photos(0, 0, 1));

        fixture
            .library
            .write("b.jpg", &TestPhoto::new(61, 40).jpeg());
        assert!(scanner.start(fixture.root.clone()));
        assert_eq!(wait(&scanner), photos(0, 1, 0));
    }

    #[test]
    fn a_scan_that_completes_another_reports_what_it_added() {
        let mut fixture = Fixture::new(&["a.mp4", "b.mp4"]);
        fixture
            .library
            .write("a.jpg", &TestPhoto::new(60, 40).jpeg());
        // As if the first scan had been stopped after its inventory.
        fixture.inventory().unwrap();
        fixture.library.write("b.mp4", b"another video");
        fixture.library.write("empty.mp4", b"");

        let scanner = Scanner::new(fixture.data.path(), || None);
        scanner.start(fixture.root.clone());
        let added = |added| Changes {
            added,
            ..Changes::default()
        };
        let expected = ScanEnd::Completed {
            photos: added(1),
            videos: added(2),
            without_ffmpeg: 2,
        };
        assert_eq!(wait(&scanner), expected);
    }

    #[test]
    fn a_scan_and_another_operation_exclude_each_other() {
        let fixture = Fixture::new(&[]);
        let scanner = Scanner::new(fixture.data.path(), || None);
        let reservation = scanner.reserve().unwrap();
        assert!(scanner.reserve().is_none());
        assert!(!scanner.start(fixture.root.clone()));
        assert!(!scanner.is_running());

        drop(reservation);
        assert!(scanner.start(fixture.root.clone()));
        wait(&scanner);
        assert!(scanner.reserve().is_some(), "released by the scan");
    }

    #[test]
    fn a_damaged_journal_is_reported_and_kept() {
        let fixture = Fixture::new(&[]);
        let journal = format!("{JOURNAL_FOLDER}/journal.sqlite");
        fixture.library.write(&journal, b"this is not a database");
        let before = fixture.library.snapshot();
        let scanner = Scanner::new(fixture.data.path(), || None);
        scanner.start(fixture.root.clone());
        assert!(matches!(wait(&scanner), ScanEnd::Completed { .. }));
        assert_eq!(fixture.problems()[0].path, JOURNAL_FOLDER);
        assert_eq!(fixture.library.snapshot(), before);
    }

    #[test]
    fn unreachable_library_is_reported() {
        let fixture = Fixture::new(&[]);
        let scanner = Scanner::new(fixture.data.path(), || None);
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
        let scanner = Scanner::new(fixture.data.path(), || None);
        assert!(scanner.start(fixture.root.clone()));
        assert!(!scanner.start(fixture.root.clone()));

        scanner.shut_down();
        assert!(!scanner.is_running());
        assert_eq!(scanner.status().last, Some(ScanEnd::Interrupted));
    }
}
