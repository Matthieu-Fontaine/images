//! Scan of a library: the inventory, the reuse of what other libraries know, the
//! search for positions, the processing of pending photos, the reading of new
//! videos, then their description by FFmpeg.

mod background;
mod details;
mod positions;
mod processing;
mod reuse;
mod videos;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use photo_core::display_path::display_path;
use photo_core::inventory::{Change, JOURNAL_FOLDER, compare};

use serde::Serialize;

use crate::ffmpeg::VideoReader;
use crate::originals::{self, Found};
use crate::store::{Store, StoreError};

use details::describe_videos;
use positions::search_positions;
use processing::{ProcessingSummary, process_pending};
use reuse::reuse_other_libraries;
use videos::{VideoProgress, process_videos};

pub use background::{ScanStatus, Scanner};

#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    #[error(
        "le dossier {} est inaccessible, l'index reste inchangé ({source})",
        display_path(&path.to_string_lossy())
    )]
    RootUnavailable { path: PathBuf, source: io::Error },
    #[error("le nom du dossier n'est pas valide en Unicode")]
    InvalidRootName,
    #[error("ce dossier contient les données de l'application, pas des photos")]
    RootInsideData,
    #[error(
        "aucune photo ni vidéo trouvée alors que l'index en connaît : le disque est peut-être débranché, \
         l'index reste inchangé"
    )]
    LooksEmpty,
    #[error("scan interrompu pendant l'inventaire, l'index reste inchangé")]
    Interrupted,
    #[error("impossible d'enregistrer une miniature ({0})")]
    Thumbnail(io::Error),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// The library and the data folder, checked and in canonical form: this makes
/// "D:\Photos" and "d:\photos\" the same library, and allows the data folder to
/// be recognised wherever it is.
#[derive(Debug)]
pub struct Location {
    root: PathBuf,
    root_name: String,
    data_dir: PathBuf,
}

impl Location {
    pub fn new(root: &Path, data_dir: &Path) -> Result<Self, ScanError> {
        let canonical = |path: &Path| {
            path.canonicalize()
                .map_err(|source| ScanError::RootUnavailable {
                    path: path.to_owned(),
                    source,
                })
        };
        let root = canonical(root)?;
        let data_dir = canonical(data_dir)?;
        // The journal of moves is at the root of a library, not a library.
        let in_journal = root.iter().any(|name| name == JOURNAL_FOLDER);
        if in_journal || root.starts_with(&data_dir) {
            return Err(ScanError::RootInsideData);
        }
        let root_name = root.to_str().ok_or(ScanError::InvalidRootName)?.to_owned();
        let location = Self {
            root,
            root_name,
            data_dir,
        };
        location.check()?;
        Ok(location)
    }

    /// How the index identifies the library.
    pub fn root_name(&self) -> &str {
        &self.root_name
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Checks that the library is still reachable.
    pub fn check(&self) -> Result<(), ScanError> {
        originals::check_root(&self.root).map_err(|source| ScanError::RootUnavailable {
            path: self.root.clone(),
            source,
        })
    }
}

/// Numbers of files, photos and videos together.
#[derive(Debug, Default)]
pub struct InventorySummary {
    pub new: usize,
    pub modified: usize,
    pub unchanged: usize,
    /// Files that were present at the previous inventory.
    pub newly_missing: usize,
    /// Files waiting to be processed, including those of previous inventories.
    pub pending: usize,
    /// Files and folders that could not be listed; details are in the index.
    pub issues: usize,
}

impl InventorySummary {
    fn seen(&self) -> usize {
        self.new + self.modified + self.unchanged
    }
}

/// How far a scan has got.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum Progress {
    /// The total is not known yet.
    Inventory {
        found: usize,
    },
    /// Looking for the places where photos were taken.
    Positions {
        finished: usize,
        total: usize,
    },
    Reading {
        finished: usize,
        total: usize,
    },
    Videos {
        finished: usize,
        total: usize,
        bytes_read: u64,
        bytes_total: u64,
    },
    /// Looking for the date and an image of each video.
    Details {
        finished: usize,
        total: usize,
    },
}

#[derive(Debug)]
pub struct ScanSummary {
    pub inventory: InventorySummary,
    /// Positions left for the next scan because this one was stopped.
    pub positions_remaining: usize,
    /// Photos only.
    pub processing: ProcessingSummary,
    pub videos: ProcessingSummary,
    /// Videos left to describe because this scan was stopped.
    pub details_remaining: usize,
    /// Videos that could not be described because FFmpeg is not installed.
    pub without_ffmpeg: usize,
}

impl ScanSummary {
    /// Whether something is left for the next scan because this one was stopped.
    pub fn is_partial(&self) -> bool {
        self.positions_remaining
            + self.processing.remaining
            + self.videos.remaining
            + self.details_remaining
            > 0
    }
}

/// Runs a whole scan. Setting `stop` ends it early; the next one resumes.
/// `reader` is `None` when FFmpeg is not installed.
pub fn run(
    store: &mut Store,
    location: &Location,
    reader: Option<&dyn VideoReader>,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<ScanSummary, ScanError> {
    let inventory = take_inventory(store, location, stop, &mut |found| {
        progress(Progress::Inventory { found });
    })?;
    let reused = reuse_other_libraries(store, location, stop)?;
    let positions_remaining = search_positions(store, location, stop, &mut |finished, total| {
        progress(Progress::Positions { finished, total });
    })?;
    let mut processing = process_pending(store, location, stop, &mut |finished, total| {
        progress(Progress::Reading { finished, total });
    })?;
    // Last: the photos are few gigabytes, and must not wait behind the videos.
    let mut videos = process_videos(store, location, stop, &mut |state| {
        let VideoProgress {
            finished,
            total,
            bytes_read,
            bytes_total,
        } = state;
        progress(Progress::Videos {
            finished,
            total,
            bytes_read,
            bytes_total,
        });
    })?;
    // For the user, a file is as new whether it had to be read or not.
    processing.include(&reused.photos);
    videos.include(&reused.videos);
    let (details_remaining, without_ffmpeg) = match reader {
        Some(reader) => {
            let remaining =
                describe_videos(store, location, reader, stop, &mut |finished, total| {
                    progress(Progress::Details { finished, total });
                })?;
            (remaining, 0)
        }
        None => (0, store.unchecked_videos(&location.root_name)?.len()),
    };
    Ok(ScanSummary {
        inventory,
        positions_remaining,
        processing,
        videos,
        details_remaining,
        without_ffmpeg,
    })
}

/// Compares the library with the index and records the differences.
///
/// Calls `progress` with the number of files found so far. All or nothing: on
/// error, or once `stop` is set, the index stays as it was.
pub fn take_inventory(
    store: &mut Store,
    location: &Location,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(usize),
) -> Result<InventorySummary, ScanError> {
    let writer = store.begin_inventory(&location.root_name)?;
    let had_files = writer.has_present_files()?;
    let mut summary = InventorySummary::default();

    for found in originals::walk(&location.root, &location.data_dir) {
        if stop.load(Ordering::Relaxed) {
            return Err(ScanError::Interrupted);
        }
        match found {
            Found::Media { kind, path, stamp } => {
                match compare(writer.known_stamp(&path)?, stamp) {
                    Change::New => {
                        writer.save_pending(kind, &path, stamp)?;
                        summary.new += 1;
                    }
                    Change::Modified => {
                        writer.save_pending(kind, &path, stamp)?;
                        summary.modified += 1;
                    }
                    Change::Unchanged => {
                        writer.mark_seen(&path)?;
                        summary.unchanged += 1;
                    }
                }
                progress(summary.seen());
            }
            Found::Other { .. } | Found::Folder(_) => {}
            Found::Issue(issue) => {
                writer.keep_unverified(&issue.path)?;
                writer.save_issue(&issue.path, &issue.reason.to_string())?;
                summary.issues += 1;
            }
        }
    }

    // An unplugged disk can leave an empty, perfectly readable folder behind.
    if had_files && summary.seen() == 0 {
        return Err(ScanError::LooksEmpty);
    }

    summary.newly_missing = writer.mark_missing()?;
    summary.pending = writer.pending_count()?;
    writer.commit()?;
    Ok(summary)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::store::Problem;
    use crate::test_support::TestFolder;

    /// A temporary library and, elsewhere, a temporary data folder.
    pub struct Fixture {
        // First, because fields are dropped in order: Windows cannot delete the
        // data folder while the index inside it is still open.
        pub store: Store,
        pub library: TestFolder,
        pub data: TestFolder,
        /// The library itself, unless a test moves it to a subfolder.
        pub root: PathBuf,
    }

    impl Fixture {
        pub fn new(files: &[&str]) -> Self {
            let library = TestFolder::new();
            for file in files {
                library.write(file, b"content");
            }
            let data = TestFolder::new();
            let store = Store::open(data.path()).unwrap();
            Self {
                store,
                root: library.path().to_owned(),
                library,
                data,
            }
        }

        pub fn location(&self) -> Location {
            Location::new(&self.root, self.data.path()).unwrap()
        }

        pub fn problems(&self) -> Vec<Problem> {
            self.store.problems(self.location().root_name()).unwrap()
        }

        pub fn scan(&mut self) -> ScanSummary {
            let (location, stop) = (self.location(), AtomicBool::new(false));
            run(&mut self.store, &location, None, &stop, &mut |_| {}).unwrap()
        }

        pub fn inventory(&mut self) -> Result<InventorySummary, ScanError> {
            let location = Location::new(&self.root, self.data.path())?;
            take_inventory(
                &mut self.store,
                &location,
                &AtomicBool::new(false),
                &mut |_| {},
            )
        }
    }

    #[test]
    fn finds_photos_and_videos_in_subfolders_and_ignores_other_files() {
        let mut fixture = Fixture::new(&["a.jpg", "Été/plage/B.HEIC", "film.mp4", "cv.pdf"]);
        let summary = fixture.inventory().unwrap();

        assert_eq!((summary.new, summary.pending), (3, 3));
        assert!(fixture.problems().is_empty());
    }

    #[test]
    fn second_inventory_only_reports_differences() {
        let mut fixture = Fixture::new(&["same.jpg", "resized.jpg", "touched.jpg"]);
        fixture.inventory().unwrap();
        fixture.library.write("resized.jpg", b"longer content");
        fixture.library.set_modified("touched.jpg", 1_000);
        fixture.library.write("new.jpg", b"content");

        let summary = fixture.inventory().unwrap();
        assert_eq!(
            (summary.new, summary.modified, summary.unchanged),
            (1, 2, 1)
        );
        assert_eq!(summary.newly_missing, 0);
    }

    #[test]
    fn removed_photo_is_marked_missing_then_recognised_when_it_returns() {
        let mut fixture = Fixture::new(&["a.jpg", "b.jpg"]);
        fixture.inventory().unwrap();

        fixture.library.rename("b.jpg", "b.away");
        assert_eq!(fixture.inventory().unwrap().newly_missing, 1);
        assert_eq!(fixture.inventory().unwrap().newly_missing, 0);

        fixture.library.rename("b.away", "b.jpg");
        let summary = fixture.inventory().unwrap();
        assert_eq!((summary.new, summary.unchanged, summary.pending), (0, 2, 2));
    }

    #[test]
    fn unreachable_folder_is_refused_and_keeps_the_index() {
        let mut fixture = Fixture::new(&["library/a.jpg"]);
        fixture.root = fixture.root.join("library");
        fixture.inventory().unwrap();

        fixture.library.rename("library", "unplugged");
        let refused = fixture.inventory();
        assert!(matches!(refused, Err(ScanError::RootUnavailable { .. })));

        fixture.library.rename("unplugged", "library");
        let summary = fixture.inventory().unwrap();
        assert_eq!((summary.new, summary.unchanged), (0, 1));
    }

    #[test]
    fn suddenly_empty_folder_is_refused_and_keeps_the_index() {
        let mut fixture = Fixture::new(&["a.jpg"]);
        fixture.inventory().unwrap();
        fixture.library.rename("a.jpg", "a.away");
        assert!(matches!(fixture.inventory(), Err(ScanError::LooksEmpty)));

        fixture.library.rename("a.away", "a.jpg");
        assert_eq!(fixture.inventory().unwrap().unchanged, 1);
    }

    #[test]
    fn interrupted_inventory_keeps_the_previous_index() {
        let mut fixture = Fixture::new(&["a.jpg"]);
        fixture.inventory().unwrap();
        fixture.library.write("b.jpg", b"content");

        let location = fixture.location();
        let stopped = take_inventory(
            &mut fixture.store,
            &location,
            &AtomicBool::new(true),
            &mut |_| {},
        );
        assert!(matches!(stopped, Err(ScanError::Interrupted)));

        let summary = fixture.inventory().unwrap();
        assert_eq!((summary.new, summary.unchanged), (1, 1));
    }

    #[test]
    fn data_and_system_folders_are_skipped() {
        let library = TestFolder::new();
        library.write("a.jpg", b"content");
        library.write("$RECYCLE.BIN/deleted.jpg", b"content");
        library.write("app/data/thumbnail.jpg", b"content");
        let data_dir = library.path().join("app").join("data");
        let mut store = Store::open(&data_dir).unwrap();

        let stop = AtomicBool::new(false);
        let location = Location::new(library.path(), &data_dir).unwrap();
        assert_eq!(
            take_inventory(&mut store, &location, &stop, &mut |_| {})
                .unwrap()
                .new,
            1
        );

        let refused = Location::new(&data_dir, &data_dir);
        assert!(matches!(refused, Err(ScanError::RootInsideData)));
    }

    #[test]
    fn inventory_leaves_the_library_unchanged() {
        let mut fixture = Fixture::new(&["a.jpg", "sub/b.png", "film.mp4", "cv.pdf"]);
        let before = fixture.library.snapshot();
        fixture.inventory().unwrap();
        fixture.inventory().unwrap();
        assert_eq!(fixture.library.snapshot(), before);
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed() {
        let mut fixture = Fixture::new(&["real/a.jpg"]);
        let root = fixture.library.path();
        std::os::unix::fs::symlink(root.join("real"), root.join("folder-link")).unwrap();
        std::os::unix::fs::symlink(root.join("real/a.jpg"), root.join("link.jpg")).unwrap();
        assert_eq!(fixture.inventory().unwrap().new, 1);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_folder_is_reported_without_losing_its_photos() {
        let mut fixture = Fixture::new(&["a.jpg", "locked/b.jpg"]);
        fixture.inventory().unwrap();

        fixture.library.set_mode("locked", 0o000);
        let summary = fixture.inventory();
        // Restore before asserting, so that the folder can always be cleaned up.
        fixture.library.set_mode("locked", 0o755);

        let summary = summary.unwrap();
        assert_eq!(summary.issues, 1);
        assert_eq!(fixture.problems()[0].path, "locked");
        assert_eq!(summary.newly_missing, 0);

        // Readable again: no longer a problem.
        fixture.inventory().unwrap();
        assert!(fixture.problems().is_empty());
    }
}
