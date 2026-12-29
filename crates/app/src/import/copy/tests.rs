//! These tests try to lose, truncate or overwrite a file, in temporary folders
//! only.

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use photo_core::inventory::{FileStamp, JOURNAL_FOLDER};

use super::super::analysis::analyse;
use super::*;
use crate::arrange::files::MoveError;
use crate::originals::{Found, IssueReason};
use crate::scan::tests::Fixture;
use crate::test_support::TestFolder;

const DRAFT: &str = ".photo-journal/import.part";

fn never() -> AtomicBool {
    AtomicBool::new(false)
}

/// A library, a disk to import from, and what the analysis found new on it.
struct Import {
    fixture: Fixture,
    usb: TestFolder,
    root: PathBuf,
    sources: Sources,
    new: Vec<SourceFile>,
}

impl Import {
    /// Each file contains its own path, so that a mix-up would be noticed.
    fn new(library: &[&str], usb_files: &[&str]) -> Self {
        let usb = TestFolder::new();
        for (index, file) in usb_files.iter().enumerate() {
            usb.write(&format!("usb/{file}"), file.as_bytes());
            usb.set_modified(&format!("usb/{file}"), 1_000_000_000 + index as u64);
        }
        Self::from(Fixture::new(library), usb)
    }

    fn from(mut fixture: Fixture, usb: TestFolder) -> Self {
        fixture.scan();
        let location = fixture.location();
        let sources = Sources::new(&location, &[usb.path().join("usb")]).unwrap();
        let mut import = Self {
            root: location.root().to_owned(),
            fixture,
            usb,
            sources,
            new: Vec::new(),
        };
        import.analyse();
        import
    }

    fn analyse(&mut self) {
        let location = self.fixture.location();
        let store = &mut self.fixture.store;
        let analysis = analyse(store, &location, &self.sources, &never(), &mut |_| {});
        self.new = analysis.unwrap().new;
    }

    fn new_paths(&self) -> Vec<&str> {
        self.new.iter().map(|file| file.path.as_str()).collect()
    }

    fn copy(&self) -> Report {
        self.copy_with(&never(), &mut |_| {}).unwrap()
    }

    fn copy_with(
        &self,
        stop: &AtomicBool,
        progress: &mut dyn FnMut(CopyProgress),
    ) -> Result<Report, ImportError> {
        copy_all(&self.root, &self.sources, &self.new, stop, progress)
    }

    /// Every file of the library but the journal: path from the root, content
    /// and date.
    fn library(&self) -> Vec<(String, Vec<u8>, SystemTime)> {
        let files = self.fixture.library.snapshot().into_iter();
        files
            .map(|(path, content, date)| {
                let path = path.strip_prefix(self.fixture.library.path()).unwrap();
                let path = RelativePath::new(path).unwrap().to_string();
                (path, content, date)
            })
            .filter(|(path, ..)| !path.starts_with(JOURNAL_FOLDER))
            .collect()
    }

    /// Absent after a successful copy, since it has taken its final name.
    fn draft_size(&self) -> u64 {
        let draft = self.root.join(DRAFT).metadata();
        draft.map_or(0, |metadata| metadata.len())
    }

    fn states(&self) -> Vec<String> {
        let journal = Journal::open(&self.root).unwrap();
        let states = journal.copy_states().into_iter();
        states.map(|(state, _)| state).collect()
    }
}

#[test]
fn new_files_are_copied_with_their_folders_and_dates() {
    let files = ["DCIM/Camera/a.jpg", "DCIM/a.jpg", "film.mp4"];
    let mut import = Import::new(&["Été/kept.jpg"], &files);
    let (library, usb) = (import.library(), import.usb.snapshot());

    let report = import.copy();
    assert_eq!((report.photos, report.videos, report.remaining), (2, 1, 0));
    assert!(report.refused.is_empty() && report.stopped.is_none());
    assert!(report.folder.starts_with("Import 20"), "{}", report.folder);

    let after = import.library();
    for (index, file) in files.iter().enumerate() {
        let place = format!("{}/{file}", report.folder);
        let (_, content, date) = after.iter().find(|(path, ..)| *path == place).unwrap();
        assert_eq!(content, file.as_bytes());
        let original = &usb
            .iter()
            .find(|(path, ..)| path.ends_with(file))
            .unwrap()
            .2;
        assert_eq!(date, original, "{index}");
    }
    assert_eq!(after.len(), library.len() + files.len());
    assert!(library.iter().all(|file| after.contains(file)));
    assert_eq!(import.usb.snapshot(), usb);
    assert_eq!(import.states(), ["copied"; 3]);
    assert_eq!(import.draft_size(), 0);

    // Everything is there, so there is nothing left to import.
    import.analyse();
    assert!(import.new.is_empty());
}

#[test]
fn two_imports_in_the_same_minute_do_not_mix() {
    let mut import = Import::new(&[], &["a.jpg"]);
    let first = import.copy();
    import.usb.write("usb/a.jpg", b"another photo");
    import.analyse();
    let second = import.copy();
    assert_ne!(first.folder, second.folder);
    let contents: Vec<_> = import.library().into_iter().map(|file| file.1).collect();
    assert_eq!(contents.len(), 2);
    assert!(contents.contains(&b"a.jpg".to_vec()));
}

#[test]
fn an_existing_file_is_never_overwritten() {
    let import = Import::new(&["taken.jpg"], &["a.jpg"]);
    // Creates the folder of the journal.
    drop(Journal::open(&import.root).unwrap());
    let before = import.library();
    let destination = RelativePath::default().portable_child("taken.jpg");
    let result = files::copy(
        &import.root,
        import.sources.get(0),
        &import.new[0],
        &destination,
        &never(),
        &mut |_| {},
    );
    let refused = matches!(result, Err(CopyError::Place(MoveError::NameTaken)));
    assert!(refused, "{result:?}");
    assert_eq!(import.library(), before);
}

#[test]
fn a_file_changed_since_the_analysis_is_refused_alone() {
    let import = Import::new(&[], &["a.jpg", "b.jpg", "c.jpg"]);
    import.usb.write("usb/b.jpg", b"changed since");
    let report = import.copy();
    assert_eq!((report.photos, report.refused.len()), (2, 1));
    assert!(report.refused[0].path.ends_with("b.jpg"));
    assert_eq!(import.states(), ["copied", "refused", "copied"]);
}

#[test]
fn the_progress_says_where_the_files_arrive() {
    let import = Import::new(&[], &["usb/a.jpg"]);
    let mut folders = Vec::new();
    let report = import.copy_with(&never(), &mut |progress| folders.extend(progress.folder));
    let arrival = report.unwrap().folder;
    assert!(import.root.join(&arrival).is_dir());
    assert!(!folders.is_empty() && folders.iter().all(|folder| *folder == arrival));
}

#[test]
fn the_progress_tells_the_copy_from_its_check() {
    let usb = TestFolder::new();
    usb.write("usb/a.mp4", &vec![1; originals::BLOCK_BYTES * 2]);
    let import = Import::from(Fixture::new(&[]), usb);
    let mut seen = Vec::new();
    let report = import.copy_with(&never(), &mut |progress| {
        let block = originals::BLOCK_BYTES as u64;
        let file = progress.file.unwrap();
        assert_eq!(file.path, "a.mp4");
        seen.push((progress.checking, file.bytes_done / block));
    });
    assert_eq!(report.unwrap().videos, 1);
    let (copying, checking) = (false, true);
    assert_eq!(
        seen,
        [
            (copying, 1),
            (copying, 2),
            (checking, 1),
            (checking, 2),
            (checking, 2)
        ]
    );
}

/// The copy is altered while it is read again, as a faulty disk would.
#[test]
fn a_copy_different_from_its_original_never_appears() {
    let usb = TestFolder::new();
    let size = originals::BLOCK_BYTES + 10;
    usb.write("usb/a.mp4", &vec![1; size]);
    usb.set_modified("usb/a.mp4", 1_000_000_000);
    let import = Import::from(Fixture::new(&[]), usb);

    let library = &import.fixture.library;
    let half_checked = (size + originals::BLOCK_BYTES) as u64 / 2;
    let mut altered = false;
    let report = import.copy_with(&never(), &mut |progress| {
        if progress.bytes_done == half_checked && !altered {
            altered = true;
            library.write(DRAFT, &vec![2; size]);
            library.set_modified(DRAFT, 1_000_000_000);
        }
    });
    let report = report.unwrap();
    assert!(altered);
    assert!(
        report.refused[0].reason.contains("différente"),
        "{report:?}"
    );
    assert!(import.library().is_empty());
    assert_eq!(import.draft_size(), 0);
}

#[test]
fn stopping_in_the_middle_of_a_file_leaves_no_partial_copy() {
    let usb = TestFolder::new();
    usb.write("usb/a.jpg", b"small");
    usb.write("usb/b.mp4", &vec![7; originals::BLOCK_BYTES * 3]);
    usb.write("usb/c.jpg", b"another");
    let mut import = Import::from(Fixture::new(&[]), usb);
    let usb = import.usb.snapshot();

    let stop = never();
    let report = import.copy_with(&stop, &mut |progress| {
        if progress.bytes_done > originals::BLOCK_BYTES as u64 {
            stop.store(true, Ordering::Relaxed);
        }
    });
    let report = report.unwrap();
    assert_eq!((report.photos, report.remaining), (1, 2));
    assert!(report.stopped.is_some() && report.refused.is_empty());
    assert_eq!(import.library().len(), 1);
    assert_eq!(import.draft_size(), 0);
    assert_eq!(import.states(), ["copied", "refused", "refused"]);
    assert_eq!(import.usb.snapshot(), usb);

    // Importing again completes, without copying the first one twice.
    import.analyse();
    assert_eq!(import.new_paths(), ["b.mp4", "c.jpg"]);
    assert_eq!(import.copy().stopped, None);
    assert_eq!(import.library().len(), 3);
}

/// As if the power had been cut after the copy of the first file, before the
/// journal knew it, and in the middle of the second.
#[test]
fn a_crash_is_understood_from_what_the_disk_shows() {
    let mut import = Import::new(&["kept.jpg"], &["a.jpg", "b.jpg"]);
    let folder = RelativePath::default().portable_child("Import");
    let copies = plan(&folder, &import.sources, &import.new);
    let mut journal = Journal::open(&import.root).unwrap();
    journal.plan_import(&folder, &copies).unwrap();
    let source = import.sources.get(0);
    let place = &copies[0].destination;
    files::copy(
        &import.root,
        source,
        &import.new[0],
        place,
        &never(),
        &mut |_| {},
    )
    .unwrap();
    drop(journal);
    import.fixture.library.write(DRAFT, b"half of b");
    let before = import.library();

    recover(&import.root).unwrap();
    assert_eq!(import.states(), ["copied", "refused"]);
    assert_eq!(import.draft_size(), 0);
    assert_eq!(import.library(), before);

    import.analyse();
    assert_eq!(import.new_paths(), ["b.jpg"]);
}

/// Another program put a file where the interrupted copy was going.
#[test]
fn a_stranger_is_not_taken_for_a_copy() {
    let import = Import::new(&[], &["a.jpg"]);
    let folder = RelativePath::default().portable_child("Import");
    let copies = plan(&folder, &import.sources, &import.new);
    let mut journal = Journal::open(&import.root).unwrap();
    journal.plan_import(&folder, &copies).unwrap();
    drop(journal);
    import.fixture.library.write("Import/a.jpg", b"other");
    recover(&import.root).unwrap();
    assert_eq!(import.states(), ["refused"]);
}

#[test]
fn an_unplugged_source_stops_the_import() {
    let import = Import::new(&[], &["a.jpg", "b.jpg", "c.jpg"]);
    let report = import.copy_with(&never(), &mut |progress| {
        if (progress.finished, progress.bytes_done) == (1, 5) {
            import.usb.rename("usb", "unplugged");
        }
    });
    let report = report.unwrap();
    assert_eq!((report.photos, report.remaining), (1, 2));
    assert!(report.stopped.unwrap().contains("inaccessible"));
    assert_eq!(import.states(), ["copied", "refused", "refused"]);
}

/// A place that is not on a disk, like a phone. It can be unplugged.
struct Memory {
    files: Vec<(&'static str, &'static [u8])>,
    unplugged: Arc<AtomicBool>,
    /// Files already read, which must not be read again.
    read: Arc<Mutex<HashMap<String, blake3::Hash>>>,
}

impl Memory {
    const STAMP_NS: i64 = 1_000_000_000_000_000_000;

    fn content(&self, path: &RelativePath) -> Result<&'static [u8], IssueReason> {
        self.check().map_err(IssueReason::Unreadable)?;
        let found = self.files.iter().find(|(name, _)| *name == path.as_str());
        Ok(found.unwrap().1)
    }

    fn stamp(content: &[u8]) -> FileStamp {
        FileStamp {
            size: content.len() as u64,
            modified_ns: Self::STAMP_NS,
        }
    }
}

impl Source for Memory {
    fn name(&self) -> String {
        "Galaxy".to_owned()
    }

    fn shown(&self) -> String {
        self.name()
    }

    fn shown_file(&self, path: &str) -> String {
        format!("Galaxy : {path}")
    }

    fn described(&self) -> String {
        "le téléphone « Galaxy »".to_owned()
    }

    fn check(&self) -> io::Result<()> {
        if self.unplugged.load(Ordering::Relaxed) {
            return Err(io::Error::other("débranché"));
        }
        Ok(())
    }

    fn files(&self) -> Box<dyn Iterator<Item = Found> + '_> {
        Box::new(self.files.iter().map(|(path, content)| Found::Media {
            kind: MediaKind::Photo,
            path: RelativePath::new(Path::new(path)).unwrap(),
            stamp: Self::stamp(content),
        }))
    }

    fn check_unchanged(&self, path: &RelativePath, known: FileStamp) -> Result<(), IssueReason> {
        assert_eq!(Self::stamp(self.content(path)?), known);
        Ok(())
    }

    fn read_blocks(
        &self,
        path: &RelativePath,
        each: &mut dyn FnMut(&[u8]) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>, IssueReason> {
        let known = self.read.lock().unwrap().contains_key(path.as_str());
        assert!(!known, "{path} is read twice");
        Ok(each(self.content(path)?))
    }

    fn known_hash(&self, path: &RelativePath, _stamp: FileStamp) -> Option<blake3::Hash> {
        self.read.lock().unwrap().get(path.as_str()).copied()
    }

    fn remember(&self, path: &RelativePath, _stamp: FileStamp, hash: &blake3::Hash) {
        self.read.lock().unwrap().insert(path.to_string(), *hash);
    }
}

/// Nothing in the import may suppose that a source is a folder.
#[test]
fn a_source_does_not_have_to_be_a_folder() {
    let mut import = Import::new(&["content.jpg"], &["replaced below.jpg"]);
    let unplugged = Arc::new(AtomicBool::new(false));
    import.sources = Sources::device(Memory {
        files: vec![
            // What the library already holds, under another name.
            ("DCIM/known.jpg", b"content"),
            ("DCIM/a.jpg", b"first"),
            // Of a size met nowhere else: not read before the copy.
            ("DCIM/b.jpg", b"the other"),
        ],
        unplugged: Arc::clone(&unplugged),
        read: Arc::default(),
    });
    import.analyse();
    assert_eq!(import.new_paths(), ["DCIM/a.jpg", "DCIM/b.jpg"]);

    let report = import.copy_with(&never(), &mut |progress| {
        if progress.finished == 1 {
            unplugged.store(true, Ordering::Relaxed);
        }
    });
    let report = report.unwrap();
    assert_eq!((report.photos, report.remaining), (1, 1));
    let reason = report.stopped.unwrap();
    assert!(reason.starts_with("le téléphone « Galaxy » est devenu inaccessible"));
    let place = format!("{}/DCIM/a.jpg", report.folder);
    let library = import.library();
    let (_, content, date) = library.iter().find(|(path, ..)| *path == place).unwrap();
    assert_eq!(content, b"first");
    assert_eq!(*date, Memory::stamp(b"first").modified());

    // Plugged in again: only what is missing is left. What the analysis or the
    // copy has read is not read again: the source would refuse.
    unplugged.store(false, Ordering::Relaxed);
    import.analyse();
    assert_eq!(import.new_paths(), ["DCIM/b.jpg"]);
}

/// Windows does not let the test rename a folder whose journal is open.
#[cfg(unix)]
#[test]
fn an_unplugged_library_is_not_a_refusal() {
    let mut fixture = Fixture::new(&["library/kept.jpg"]);
    fixture.root = fixture.root.join("library");
    let usb = TestFolder::new();
    usb.write("usb/a.jpg", b"first");
    usb.write("usb/b.jpg", b"other");
    let import = Import::from(fixture, usb);
    let folder = &import.fixture.library;
    let result = import.copy_with(&never(), &mut |progress| {
        if (progress.finished, progress.bytes_done) == (1, 5) {
            folder.rename("library", "unplugged");
        }
    });
    assert!(
        matches!(result, Err(ImportError::Unreachable(_))),
        "{result:?}"
    );
    assert!(matches!(
        recover(&import.root),
        Err(ImportError::Unreachable(_))
    ));

    folder.rename("unplugged", "library");
    recover(&import.root).unwrap();
    assert_eq!(import.states(), ["copied", "refused"]);
}

/// Emptying the draft must not empty the file a link leads to.
#[cfg(unix)]
#[test]
fn a_link_in_place_of_the_draft_is_refused() {
    let import = Import::new(&["precious.jpg"], &["a.jpg"]);
    drop(Journal::open(&import.root).unwrap());
    let precious = import.root.join("precious.jpg");
    std::os::unix::fs::symlink(&precious, import.root.join(DRAFT)).unwrap();
    let report = import.copy();
    assert_eq!((report.photos, report.refused.len()), (0, 1));
    assert_eq!(std::fs::read(precious).unwrap(), b"content");
}

#[test]
fn a_full_disk_is_told_from_a_bad_file() {
    let error = |kind| CopyError::Draft(io::Error::from(kind));
    assert!(error(io::ErrorKind::StorageFull).is_disk_full());
    // Over 4 GB on a FAT disk: the other files can still be copied.
    assert!(!error(io::ErrorKind::FileTooLarge).is_disk_full());
}
