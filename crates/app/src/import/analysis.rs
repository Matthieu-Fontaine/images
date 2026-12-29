//! Finds what is new in the sources. Reads only: neither the sources nor the
//! files of the library are changed.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use photo_core::android::{Leftover, leftover};
use photo_core::import::must_compare;
use photo_core::inventory::FileStamp;
use photo_core::media_kind::MediaKind;
use photo_core::relative_path::RelativePath;
use serde::Serialize;

use super::source::{Source, described_folder};
use super::sources::Sources;
use crate::originals::{self, Found, IssueReason};
use crate::phone::PhoneError;
use crate::scan::{self, Location, ScanError};
use crate::store::{KnownFile, Store, StoreError};

#[derive(Debug, thiserror::Error)]
pub enum AnalysisError {
    #[error("analyse arrêtée")]
    Stopped,
    #[error("{place} est devenu inaccessible ({source})")]
    Unreachable { place: String, source: io::Error },
    #[error(transparent)]
    Phone(#[from] PhoneError),
    #[error(transparent)]
    Inventory(ScanError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// The file being read, for a bar of its own: a video can take minutes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CurrentFile {
    /// Relative to its source.
    pub path: String,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

/// How far an analysis has got.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Progress {
    /// Opening the phone.
    Connecting,
    /// Making sure the index matches the library.
    Library { found: usize },
    /// Listing the sources. The total is not known yet.
    Listing {
        found: usize,
        /// Only counted on a phone, where each one takes time.
        folders: usize,
        /// How many there were last time, if this phone is known.
        folders_expected: Option<usize>,
    },
    /// Reading the files that may already be in the library. Those already read
    /// during another import do not count: they take no time.
    Comparing {
        finished: usize,
        total: usize,
        bytes_read: u64,
        bytes_total: u64,
        file: CurrentFile,
    },
}

/// A file of a source, relative to that source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// Its position, for [`Sources::get`].
    pub source: usize,
    pub path: RelativePath,
    pub kind: MediaKind,
    pub stamp: FileStamp,
}

/// What was found in the sources.
#[derive(Debug, Default)]
pub struct Analysis {
    /// To copy: absent from the library, and each content only once.
    pub new: Vec<SourceFile>,
    /// Kinds of the files whose content is in the library.
    present: Vec<MediaKind>,
    /// Kinds of the files identical to a new one, elsewhere in the sources.
    repeated: Vec<MediaKind>,
    ignored: BTreeMap<String, usize>,
    /// Folders of thumbnails made by Android, with the position of their source.
    thumbnails: HashSet<(usize, String)>,
    /// Photos and videos that the user has put in the trash of the phone.
    trashed: usize,
    folders: Vec<NewInFolder>,
    problems: Vec<SourceProblem>,
}

/// What the user must know before confirming.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub photos: Tally,
    pub videos: Tally,
    pub bytes_to_copy: u64,
    /// Files that are neither photos nor videos, most numerous first.
    pub ignored: Vec<Ignored>,
    /// Left out on purpose: see [`Leftover`].
    pub thumbnail_folders: usize,
    pub trashed: usize,
    /// Where the new files are, the fullest folder first.
    pub folders: Vec<NewInFolder>,
    /// Files and folders that could not be read, hence not imported.
    pub problems: Vec<SourceProblem>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Tally {
    pub new: usize,
    pub present: usize,
    pub repeated: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ignored {
    /// Empty for files without one.
    pub extension: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NewInFolder {
    /// Whole path, since there can be several sources.
    pub folder: String,
    pub photos: usize,
    pub videos: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceProblem {
    /// Whole path, since there can be several sources.
    pub path: String,
    pub reason: String,
}

impl Analysis {
    pub fn summary(&self) -> Summary {
        let tally = |kind| {
            let count = |kinds: &[MediaKind]| kinds.iter().filter(|other| **other == kind).count();
            Tally {
                new: self.new.iter().filter(|file| file.kind == kind).count(),
                present: count(&self.present),
                repeated: count(&self.repeated),
            }
        };
        let mut ignored: Vec<_> = self
            .ignored
            .iter()
            .map(|(extension, count)| Ignored {
                extension: extension.clone(),
                count: *count,
            })
            .collect();
        // This sort keeps the alphabetical order between equal numbers.
        ignored.sort_by_key(|ignored| Reverse(ignored.count));
        Summary {
            photos: tally(MediaKind::Photo),
            videos: tally(MediaKind::Video),
            bytes_to_copy: self.new.iter().map(|file| file.stamp.size).sum(),
            ignored,
            thumbnail_folders: self.thumbnails.len(),
            trashed: self.trashed,
            folders: self.folders.clone(),
            problems: self.problems.clone(),
        }
    }

    /// Notes what Android left there. `false` for anything else.
    fn set_aside(&mut self, source: usize, path: &RelativePath) -> bool {
        let mut folder = RelativePath::default();
        for name in path.segments() {
            folder = folder.foreign_child(name).unwrap_or(folder);
            match leftover(name) {
                Some(Leftover::Thumbnails) => {
                    self.thumbnails.insert((source, folder.to_string()));
                    return true;
                }
                Some(Leftover::Trashed) => {
                    self.trashed += 1;
                    return true;
                }
                None => {}
            }
        }
        false
    }

    fn report(&mut self, source: &dyn Source, path: &str, reason: &IssueReason) {
        self.problems.push(SourceProblem {
            path: source.shown_file(path),
            reason: reason.to_string(),
        });
    }
}

/// Compares the sources with the library. Setting `stop` ends it early, without
/// a result.
pub fn analyse(
    store: &mut Store,
    location: &Location,
    sources: &Sources,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<Analysis, AnalysisError> {
    // What changed since the last scan matters: a photo added by hand must not
    // be imported again, and a photo removed is no longer present.
    scan::take_inventory(store, location, stop, &mut |found| {
        progress(Progress::Library { found });
    })
    .map_err(|error| match error {
        ScanError::Interrupted => AnalysisError::Stopped,
        error => AnalysisError::Inventory(error),
    })?;
    let mut library = Library {
        root: location.root(),
        by_size: store.files_by_size(location.root_name())?,
    };

    let mut analysis = Analysis::default();
    let files = list(sources, stop, &mut analysis, progress)?;

    let sizes: Vec<_> = files.iter().map(|file| file.stamp.size).collect();
    let library_sizes = library.by_size.keys().copied().collect();
    let to_compare = must_compare(&sizes, &library_sizes);

    // Only asked for the files to compare, in the same order.
    let known: Vec<_> = files
        .iter()
        .zip(&to_compare)
        .map(|(file, compare)| {
            let source = sources.get(file.source);
            compare.then(|| source.known_hash(&file.path, file.stamp))
        })
        .collect();
    let to_read = || {
        let files = files.iter().zip(&known);
        files.filter(|(_, known)| matches!(known, Some(None)))
    };
    let total = to_read().count();
    let bytes_total = to_read().map(|(file, _)| file.stamp.size).sum();
    let (mut finished, mut bytes_read) = (0, 0);
    // Contents already met in the sources.
    let mut met = HashSet::new();

    for (file, known) in files.iter().zip(known) {
        if stop.load(Ordering::Relaxed) {
            return Err(AnalysisError::Stopped);
        }
        let Some(known) = known else {
            analysis.new.push(file.clone());
            continue;
        };
        let source = sources.get(file.source);
        let before = bytes_read;
        let mut show = |finished, bytes_done| {
            progress(Progress::Comparing {
                finished,
                total,
                bytes_read: before + bytes_done,
                bytes_total,
                file: CurrentFile {
                    path: file.path.to_string(),
                    bytes_done,
                    bytes_total: file.stamp.size,
                },
            });
        };
        let must_read = known.is_none();
        let hash = if must_read {
            let mut bytes_done = 0;
            let mut each = |length| {
                bytes_done += length;
                show(finished, bytes_done);
            };
            let hash = hash_blocks(stop, &mut each, |block| {
                source.read_blocks(&file.path, block)
            });
            if let Ok(Some(hash)) = &hash {
                source.remember(&file.path, file.stamp, hash);
            }
            hash
        } else {
            Ok(known)
        };
        match hash {
            Ok(None) => return Err(AnalysisError::Stopped),
            Ok(Some(hash)) => {
                if library.contains(file.stamp.size, &hash, stop)? {
                    analysis.present.push(file.kind);
                } else if met.insert(hash) {
                    analysis.new.push(file.clone());
                } else {
                    analysis.repeated.push(file.kind);
                }
            }
            // A phone gives up what it was doing when asked to stop.
            Err(_) if stop.load(Ordering::Relaxed) => return Err(AnalysisError::Stopped),
            Err(reason) => {
                // One bad file is normal; an unplugged disk must stop everything.
                check(source)?;
                analysis.report(source, file.path.as_str(), &reason);
            }
        }
        if must_read {
            // Exact again, even if the file could not be read to its end.
            bytes_read = before + file.stamp.size;
            finished += 1;
            show(finished, file.stamp.size);
        }
    }
    analysis.folders = count_by_folder(sources, &analysis.new);
    Ok(analysis)
}

fn count_by_folder(sources: &Sources, new: &[SourceFile]) -> Vec<NewInFolder> {
    let mut counts: BTreeMap<(usize, &str), (usize, usize)> = BTreeMap::new();
    for file in new {
        let (photos, videos) = counts.entry((file.source, file.path.folder())).or_default();
        match file.kind {
            MediaKind::Photo => *photos += 1,
            MediaKind::Video => *videos += 1,
        }
    }
    let mut folders: Vec<_> = counts
        .into_iter()
        .map(|((source, folder), (photos, videos))| NewInFolder {
            folder: sources.get(source).shown_file(folder),
            photos,
            videos,
        })
        .collect();
    // This sort keeps the alphabetical order between equal numbers.
    folders.sort_by_key(|folder| Reverse(folder.photos + folder.videos));
    folders
}

/// Photos and videos of all the sources, always in the same order: of several
/// identical files, the first one is copied.
fn list(
    sources: &Sources,
    stop: &AtomicBool,
    analysis: &mut Analysis,
    progress: &mut dyn FnMut(Progress),
) -> Result<Vec<SourceFile>, AnalysisError> {
    let mut files = Vec::new();
    let mut folders = 0;
    for (index, source) in sources.iter().enumerate() {
        let folders_expected = source.expected_folders();
        for found in source.files() {
            if stop.load(Ordering::Relaxed) {
                return Err(AnalysisError::Stopped);
            }
            match found {
                Found::Folder(path) => {
                    analysis.set_aside(index, &path);
                    folders += 1;
                    progress(Progress::Listing {
                        found: files.len(),
                        folders,
                        folders_expected,
                    });
                }
                Found::Media { path, .. } if analysis.set_aside(index, &path) => {}
                Found::Media { path, stamp, .. } if stamp.size == 0 => {
                    analysis.report(source, path.as_str(), &IssueReason::Empty);
                }
                Found::Media { kind, path, stamp } => {
                    files.push(SourceFile {
                        source: index,
                        path,
                        kind,
                        stamp,
                    });
                    progress(Progress::Listing {
                        found: files.len(),
                        folders,
                        folders_expected,
                    });
                }
                Found::Other { extension } => {
                    *analysis
                        .ignored
                        .entry(extension.unwrap_or_default())
                        .or_default() += 1;
                }
                Found::Issue(issue) => {
                    check(source)?;
                    analysis.report(source, &issue.path, &issue.reason);
                }
            }
        }
    }
    files.sort_by(|one, other| {
        (one.source, one.path.as_str()).cmp(&(other.source, other.path.as_str()))
    });
    Ok(files)
}

/// What the library already holds.
struct Library<'a> {
    root: &'a Path,
    by_size: HashMap<u64, Vec<KnownFile>>,
}

impl Library<'_> {
    /// Whether this content is really in the library. The user may erase the
    /// source because of this answer, so a file counts only if it is still on
    /// the disk as the index knows it.
    fn contains(
        &mut self,
        size: u64,
        hash: &blake3::Hash,
        stop: &AtomicBool,
    ) -> Result<bool, AnalysisError> {
        let Some(files) = self.by_size.get_mut(&size) else {
            return Ok(false);
        };
        read_missing_hashes(self.root, files, stop)?;
        for file in files.iter().filter(|file| file.hash == Some(*hash)) {
            if originals::unchanged_file(self.root, &file.path, file.stamp).is_ok() {
                return Ok(true);
            }
            check_library(self.root)?;
        }
        Ok(false)
    }
}

/// Reads the files that no scan has read yet, once. One that cannot be read is
/// forgotten: at worst its twin is copied, which loses nothing.
fn read_missing_hashes(
    root: &Path,
    files: &mut Vec<KnownFile>,
    stop: &AtomicBool,
) -> Result<(), AnalysisError> {
    for file in files.iter_mut().filter(|file| file.hash.is_none()) {
        match hash_file(root, &file.path, stop, &mut |_| {}) {
            Ok(None) => return Err(AnalysisError::Stopped),
            Ok(hash) => file.hash = hash,
            Err(_) => check_library(root)?,
        }
    }
    files.retain(|file| file.hash.is_some());
    Ok(())
}

/// `None` if `stop` was set before the end. Calls `each` with the length of
/// every block read.
pub fn hash_file(
    root: &Path,
    path: &RelativePath,
    stop: &AtomicBool,
    each: &mut dyn FnMut(u64),
) -> Result<Option<blake3::Hash>, IssueReason> {
    hash_blocks(stop, each, |block| {
        originals::read_blocks(root, path, block)
    })
}

/// Same, for a file that `read` gives block by block.
fn hash_blocks(
    stop: &AtomicBool,
    each: &mut dyn FnMut(u64),
    read: impl FnOnce(&mut dyn FnMut(&[u8]) -> ControlFlow<()>) -> Result<ControlFlow<()>, IssueReason>,
) -> Result<Option<blake3::Hash>, IssueReason> {
    let mut hasher = blake3::Hasher::new();
    let end = read(&mut |block| {
        if stop.load(Ordering::Relaxed) {
            return ControlFlow::Break(());
        }
        hasher.update(block);
        each(block.len() as u64);
        ControlFlow::Continue(())
    })?;
    Ok(end.is_continue().then(|| hasher.finalize()))
}

fn check(source: &dyn Source) -> Result<(), AnalysisError> {
    source.check().map_err(|error| AnalysisError::Unreachable {
        place: source.described(),
        source: error,
    })
}

fn check_library(root: &Path) -> Result<(), AnalysisError> {
    originals::check_root(root).map_err(|source| AnalysisError::Unreachable {
        place: described_folder(root),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::tests::Fixture;
    use crate::test_support::TestFolder;

    fn run(fixture: &mut Fixture, folders: &[&TestFolder]) -> Analysis {
        let location = fixture.location();
        let folders: Vec<_> = folders.iter().map(|usb| usb.path().to_owned()).collect();
        let sources = Sources::new(&location, &folders).unwrap();
        let stop = AtomicBool::new(false);
        analyse(&mut fixture.store, &location, &sources, &stop, &mut |_| {}).unwrap()
    }

    fn new_paths(analysis: &Analysis) -> Vec<(usize, &str)> {
        let files = analysis.new.iter();
        files
            .map(|file| (file.source, file.path.as_str()))
            .collect()
    }

    #[test]
    fn sorts_the_sources_by_content_and_changes_nothing() {
        let mut fixture = Fixture::new(&[]);
        fixture.library.write("Été/known.jpg", b"known content");
        fixture.library.write("film.mp4", b"known video");
        fixture.scan();
        let (usb, card) = (TestFolder::new(), TestFolder::new());
        usb.write("DCIM/renamed.jpg", b"known content");
        // As long as a known one, but different.
        usb.write("DCIM/same size.jpg", b"other content");
        usb.write("DCIM/unique.HEIC", b"a size of its own");
        usb.write("DCIM/clip.mp4", b"known video");
        usb.write("cv.pdf", b"pdf");
        usb.write("a.GIF", b"gif");
        usb.write("b.gif", b"gif");
        usb.write("no extension", b"text");
        usb.write("empty.jpg", b"");
        card.write("copy.jpg", b"other content");
        card.write("new.mov", b"new video of the card");
        let before = [&fixture.library, &usb, &card].map(TestFolder::snapshot);

        let analysis = run(&mut fixture, &[&usb, &card]);
        assert_eq!(
            new_paths(&analysis),
            [
                (0, "DCIM/same size.jpg"),
                (0, "DCIM/unique.HEIC"),
                (1, "new.mov")
            ]
        );
        let summary = analysis.summary();
        let tally = |new, present, repeated| Tally {
            new,
            present,
            repeated,
        };
        assert_eq!(summary.photos, tally(2, 1, 1));
        assert_eq!(summary.videos, tally(1, 1, 0));
        assert_eq!(summary.bytes_to_copy, 13 + 17 + 21);
        let ignored = summary.ignored.iter();
        let ignored: Vec<_> = ignored
            .map(|ignored| (ignored.extension.as_str(), ignored.count))
            .collect();
        assert_eq!(ignored, [("gif", 2), ("", 1), ("pdf", 1)]);
        assert_eq!(summary.problems.len(), 1);
        assert!(summary.problems[0].path.ends_with("empty.jpg"));

        let after = [&fixture.library, &usb, &card].map(TestFolder::snapshot);
        assert_eq!(after, before);
    }

    #[test]
    fn what_android_leaves_is_set_aside_and_the_rest_counted_by_folder() {
        let mut fixture = Fixture::new(&[]);
        let usb = TestFolder::new();
        for path in [
            "Pictures/.thumbnails/1.jpg",
            "Pictures/.thumbnails/2.jpg",
            "Movies/.thumbnails/1.jpg",
            "DCIM/Camera/.trashed-1769000000-old.jpg",
            "DCIM/Camera/a.jpg",
            "DCIM/Camera/film.mp4",
            "WhatsApp/.Statuses/b.jpg",
        ] {
            usb.write(path, path.as_bytes());
        }
        let analysis = run(&mut fixture, &[&usb]);
        assert_eq!(
            new_paths(&analysis),
            [
                (0, "DCIM/Camera/a.jpg"),
                (0, "DCIM/Camera/film.mp4"),
                (0, "WhatsApp/.Statuses/b.jpg")
            ]
        );
        let summary = analysis.summary();
        assert_eq!((summary.thumbnail_folders, summary.trashed), (2, 1));
        let folders = summary.folders.iter();
        let counts: Vec<_> = folders.map(|new| (new.photos, new.videos)).collect();
        assert_eq!(counts, [(1, 1), (1, 0)]);
        assert!(summary.folders[0].folder.ends_with("Camera"));
    }

    /// The source may be erased afterwards: a photo that has left the library
    /// must not be said to be there.
    #[test]
    fn a_photo_no_longer_in_the_library_is_new() {
        let mut fixture = Fixture::new(&["kept.jpg"]);
        fixture.library.write("removed.jpg", b"first photo");
        fixture.library.write("edited.jpg", b"second photo");
        fixture.scan();
        fixture.library.rename("removed.jpg", "removed.away");
        fixture.library.write("edited.jpg", b"SECOND photo");
        // Written too soon after the first version to get another date on Linux.
        fixture.library.set_modified("edited.jpg", 1_000);
        let usb = TestFolder::new();
        usb.write("a.jpg", b"first photo");
        usb.write("b.jpg", b"second photo");
        usb.write("c.jpg", b"SECOND photo");

        let analysis = run(&mut fixture, &[&usb]);
        assert_eq!(new_paths(&analysis), [(0, "a.jpg"), (0, "b.jpg")]);
        assert_eq!(analysis.present.len(), 1);
    }

    /// Between the inventory and the comparison, which can last an hour.
    #[test]
    fn a_photo_removed_during_the_analysis_does_not_count() {
        let mut fixture = Fixture::new(&["a.jpg", "b.jpg"]);
        fixture.scan();
        let location = fixture.location();
        let mut library = Library {
            root: location.root(),
            by_size: fixture.store.files_by_size(location.root_name()).unwrap(),
        };
        let (hash, stop) = (blake3::hash(b"content"), AtomicBool::new(false));
        fixture.library.rename("a.jpg", "a.away");
        assert!(library.contains(7, &hash, &stop).unwrap(), "b is left");
        fixture.library.rename("b.jpg", "b.away");
        assert!(!library.contains(7, &hash, &stop).unwrap());
    }

    #[test]
    fn photos_never_scanned_are_recognised() {
        let mut fixture = Fixture::new(&["added by hand.jpg"]);
        let usb = TestFolder::new();
        usb.write("a.jpg", b"content");
        let analysis = run(&mut fixture, &[&usb]);
        assert!(analysis.new.is_empty());
        assert_eq!(analysis.present, [MediaKind::Photo]);
    }

    #[test]
    fn an_empty_library_receives_everything() {
        let mut fixture = Fixture::new(&[]);
        let usb = TestFolder::new();
        usb.write("a.jpg", b"content");
        assert_eq!(new_paths(&run(&mut fixture, &[&usb])), [(0, "a.jpg")]);
    }

    #[test]
    fn the_progress_follows_each_file_and_the_whole() {
        let size = originals::BLOCK_BYTES * 2;
        let mut fixture = Fixture::new(&[]);
        let usb = TestFolder::new();
        usb.write("a.mp4", &vec![1; size]);
        usb.write("b.mp4", &vec![2; size]);
        let location = fixture.location();
        let sources = Sources::new(&location, &[usb.path().to_owned()]).unwrap();
        let mut seen = Vec::new();
        let mut note = |step| {
            if let Progress::Comparing {
                finished,
                bytes_read,
                bytes_total,
                file,
                ..
            } = step
            {
                assert_eq!(
                    (bytes_total, file.bytes_total),
                    (size as u64 * 2, size as u64)
                );
                let block = originals::BLOCK_BYTES as u64;
                seen.push((
                    finished,
                    bytes_read / block,
                    file.path,
                    file.bytes_done / block,
                ));
            }
        };
        let stop = AtomicBool::new(false);
        analyse(&mut fixture.store, &location, &sources, &stop, &mut note).unwrap();
        let (a, b) = ("a.mp4".to_owned(), "b.mp4".to_owned());
        assert_eq!(
            seen,
            [
                (0, 1, a.clone(), 1),
                (0, 2, a.clone(), 2),
                (1, 2, a, 2),
                (1, 3, b.clone(), 1),
                (1, 4, b.clone(), 2),
                (2, 4, b, 2)
            ]
        );
    }

    #[test]
    fn a_stop_or_an_unplugged_disk_gives_no_result() {
        // Longer than one block, to stop in the middle of the file.
        let video = vec![7; originals::BLOCK_BYTES * 3];
        let mut fixture = Fixture::new(&[]);
        fixture.library.write("a.mp4", &video);
        fixture.scan();
        let usb = TestFolder::new();
        usb.write("card/a.mp4", &video);
        let location = fixture.location();
        let sources = Sources::new(&location, &[usb.path().join("card")]).unwrap();

        let (stop, mut last_read) = (AtomicBool::new(false), 0);
        let stopped = analyse(
            &mut fixture.store,
            &location,
            &sources,
            &stop,
            &mut |step| {
                if let Progress::Comparing { bytes_read, .. } = step {
                    last_read = bytes_read;
                    stop.store(true, Ordering::Relaxed);
                }
            },
        );
        assert!(matches!(stopped, Err(AnalysisError::Stopped)));
        assert_eq!(last_read, originals::BLOCK_BYTES as u64);

        usb.rename("card", "unplugged");
        let stop = AtomicBool::new(false);
        let lost = analyse(&mut fixture.store, &location, &sources, &stop, &mut |_| {});
        assert!(matches!(lost, Err(AnalysisError::Unreachable { .. })));
    }
}
