//! Scan of a library. For now, only its first phase: the inventory.

use std::io;
use std::path::{Path, PathBuf};

use photo_core::inventory::{Change, compare};

use crate::originals::{self, Found, Issue};
use crate::store::{Store, StoreError};

#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    #[error("le dossier {path} est inaccessible, l'index reste inchangé ({source})")]
    RootUnavailable { path: PathBuf, source: io::Error },
    #[error("le nom du dossier n'est pas valide en Unicode")]
    InvalidRootName,
    #[error("ce dossier contient les données de l'application, pas des photos")]
    RootInsideData,
    #[error(
        "aucune photo trouvée alors que l'index en connaît : le disque est peut-être débranché, \
         l'index reste inchangé"
    )]
    LooksEmpty,
    #[error(transparent)]
    Store(#[from] StoreError),
}

#[derive(Debug, Default)]
pub struct InventorySummary {
    pub new: usize,
    pub modified: usize,
    pub unchanged: usize,
    /// Photos that were present at the previous inventory.
    pub newly_missing: usize,
    /// Photos waiting to be processed, including those of previous inventories.
    pub pending: usize,
    pub videos: usize,
    pub issues: Vec<Issue>,
}

/// Compares the library with the index and records the differences.
///
/// All or nothing: on error, the index stays as it was.
pub fn take_inventory(
    store: &mut Store,
    root: &Path,
    data_dir: &Path,
) -> Result<InventorySummary, ScanError> {
    let unavailable = |source| ScanError::RootUnavailable {
        path: root.to_owned(),
        source,
    };
    // Canonical paths make "D:\Photos" and "d:\photos\" the same library, and
    // allow the data folder to be recognised wherever it is.
    let canonical_root = root.canonicalize().map_err(unavailable)?;
    originals::check_root(&canonical_root).map_err(unavailable)?;
    let data_dir = data_dir.canonicalize().map_err(unavailable)?;
    if canonical_root.starts_with(&data_dir) {
        return Err(ScanError::RootInsideData);
    }

    let root_name = canonical_root.to_str().ok_or(ScanError::InvalidRootName)?;
    let writer = store.begin_inventory(root_name)?;
    let had_photos = writer.has_present_photos()?;
    let mut summary = InventorySummary::default();

    for found in originals::walk(&canonical_root, &data_dir) {
        match found {
            Found::Photo { path, stamp } => match compare(writer.known_stamp(&path)?, stamp) {
                Change::New => {
                    writer.save_pending(&path, stamp)?;
                    summary.new += 1;
                }
                Change::Modified => {
                    writer.save_pending(&path, stamp)?;
                    summary.modified += 1;
                }
                Change::Unchanged => {
                    writer.mark_seen(&path)?;
                    summary.unchanged += 1;
                }
            },
            Found::Video => summary.videos += 1,
            Found::Issue(issue) => {
                writer.keep_unverified(&issue.path)?;
                summary.issues.push(issue);
            }
        }
    }

    // An unplugged disk can leave an empty, perfectly readable folder behind.
    let seen = summary.new + summary.modified + summary.unchanged;
    if had_photos && seen == 0 {
        return Err(ScanError::LooksEmpty);
    }

    summary.newly_missing = writer.mark_missing()?;
    summary.pending = writer.pending_count()?;
    writer.commit()?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestFolder;

    /// A temporary library and, elsewhere, a temporary data folder.
    struct Fixture {
        // First, because fields are dropped in order: Windows cannot delete the
        // data folder while the index inside it is still open.
        store: Store,
        library: TestFolder,
        data: TestFolder,
    }

    impl Fixture {
        fn new(files: &[&str]) -> Self {
            let library = TestFolder::new();
            for file in files {
                library.write(file, b"content");
            }
            let data = TestFolder::new();
            let store = Store::open(data.path()).unwrap();
            Self {
                store,
                library,
                data,
            }
        }

        fn scan(&mut self) -> Result<InventorySummary, ScanError> {
            take_inventory(&mut self.store, self.library.path(), self.data.path())
        }
    }

    #[test]
    fn finds_photos_in_subfolders_and_ignores_other_files() {
        let mut fixture = Fixture::new(&["a.jpg", "Été/plage/B.HEIC", "film.mp4", "cv.pdf"]);
        let summary = fixture.scan().unwrap();

        assert_eq!((summary.new, summary.videos), (2, 1));
        assert_eq!(summary.pending, 2);
        assert!(summary.issues.is_empty());
    }

    #[test]
    fn second_inventory_only_reports_differences() {
        let mut fixture = Fixture::new(&["same.jpg", "resized.jpg", "touched.jpg"]);
        fixture.scan().unwrap();
        fixture.library.write("resized.jpg", b"longer content");
        fixture.library.set_modified("touched.jpg", 1_000);
        fixture.library.write("new.jpg", b"content");

        let summary = fixture.scan().unwrap();
        assert_eq!(
            (summary.new, summary.modified, summary.unchanged),
            (1, 2, 1)
        );
        assert_eq!(summary.newly_missing, 0);
    }

    #[test]
    fn removed_photo_is_marked_missing_then_recognised_when_it_returns() {
        let mut fixture = Fixture::new(&["a.jpg", "b.jpg"]);
        fixture.scan().unwrap();

        fixture.library.rename("b.jpg", "b.away");
        assert_eq!(fixture.scan().unwrap().newly_missing, 1);
        assert_eq!(fixture.scan().unwrap().newly_missing, 0);

        fixture.library.rename("b.away", "b.jpg");
        let summary = fixture.scan().unwrap();
        assert_eq!((summary.new, summary.unchanged, summary.pending), (0, 2, 2));
    }

    #[test]
    fn unreachable_folder_is_refused_and_keeps_the_index() {
        let parent = TestFolder::new();
        parent.write("library/a.jpg", b"content");
        let data = TestFolder::new();
        let mut store = Store::open(data.path()).unwrap();
        let root = parent.path().join("library");
        take_inventory(&mut store, &root, data.path()).unwrap();

        parent.rename("library", "unplugged");
        let refused = take_inventory(&mut store, &root, data.path());
        assert!(matches!(refused, Err(ScanError::RootUnavailable { .. })));

        parent.rename("unplugged", "library");
        let summary = take_inventory(&mut store, &root, data.path()).unwrap();
        assert_eq!((summary.new, summary.unchanged), (0, 1));
    }

    #[test]
    fn suddenly_empty_folder_is_refused_and_keeps_the_index() {
        let mut fixture = Fixture::new(&["a.jpg"]);
        fixture.scan().unwrap();
        fixture.library.rename("a.jpg", "a.away");
        assert!(matches!(fixture.scan(), Err(ScanError::LooksEmpty)));

        fixture.library.rename("a.away", "a.jpg");
        assert_eq!(fixture.scan().unwrap().unchanged, 1);
    }

    #[test]
    fn data_and_system_folders_are_skipped() {
        let library = TestFolder::new();
        library.write("a.jpg", b"content");
        library.write("$RECYCLE.BIN/deleted.jpg", b"content");
        library.write("app/data/thumbnail.jpg", b"content");
        let data_dir = library.path().join("app").join("data");
        let mut store = Store::open(&data_dir).unwrap();

        let summary = take_inventory(&mut store, library.path(), &data_dir).unwrap();
        assert_eq!(summary.new, 1);

        let refused = take_inventory(&mut store, &data_dir, &data_dir);
        assert!(matches!(refused, Err(ScanError::RootInsideData)));
    }

    #[test]
    fn inventory_leaves_the_library_unchanged() {
        let mut fixture = Fixture::new(&["a.jpg", "sub/b.png", "film.mp4", "cv.pdf"]);
        let before = fixture.library.snapshot();
        fixture.scan().unwrap();
        fixture.scan().unwrap();
        assert_eq!(fixture.library.snapshot(), before);
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed() {
        let mut fixture = Fixture::new(&["real/a.jpg"]);
        let root = fixture.library.path();
        std::os::unix::fs::symlink(root.join("real"), root.join("folder-link")).unwrap();
        std::os::unix::fs::symlink(root.join("real/a.jpg"), root.join("link.jpg")).unwrap();
        assert_eq!(fixture.scan().unwrap().new, 1);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_folder_is_reported_without_losing_its_photos() {
        let mut fixture = Fixture::new(&["a.jpg", "locked/b.jpg"]);
        fixture.scan().unwrap();

        fixture.library.set_mode("locked", 0o000);
        let summary = fixture.scan();
        // Restore before asserting, so that the folder can always be cleaned up.
        fixture.library.set_mode("locked", 0o755);

        let summary = summary.unwrap();
        assert_eq!(summary.issues.len(), 1);
        assert_eq!(summary.issues[0].path, "locked");
        assert_eq!(summary.newly_missing, 0);
    }
}
