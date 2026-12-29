//! Second phase of a scan: reads each pending photo, once.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::{io, thread};

use photo_core::media_kind::MediaKind;

use super::{Location, ScanError};
use crate::media::{self, MediaError, PhotoDetails};
use crate::originals::{self, IssueReason};
use crate::store::{PendingFile, Saved, Store};
use crate::thumbnails::ThumbnailCache;

/// More threads would use more memory and slow down hard disks.
const MAX_WORKERS: usize = 4;

#[derive(Debug, Default)]
pub struct ProcessingSummary {
    pub done: usize,
    /// Among `done`, photos recognised as moved or renamed.
    pub moved: usize,
    /// Among `done`, files already known whose content has changed.
    pub modified: usize,
    /// Photos whose content cannot be decoded. Not retried until they change.
    pub failed: usize,
    /// Photos that could not be read this time. The next scan retries them.
    pub postponed: usize,
    /// Photos left for the next scan because this one was stopped.
    pub remaining: usize,
}

impl ProcessingSummary {
    pub fn count_saved(&mut self, saved: &Saved) {
        self.done += 1;
        match saved {
            Saved::Added => {}
            Saved::Modified => self.modified += 1,
            Saved::Moved => self.moved += 1,
        }
    }

    /// Adds the files that were settled without being read.
    pub fn include(&mut self, reused: &Self) {
        self.done += reused.done;
        self.moved += reused.moved;
        self.modified += reused.modified;
        self.failed += reused.failed;
    }
}

enum Outcome {
    Done(blake3::Hash, PhotoDetails),
    Failed(blake3::Hash, MediaError),
    Unread(IssueReason),
    ThumbnailNotSaved(io::Error),
}

/// Processes every pending photo, calling `progress(finished, total)` after each.
///
/// Setting `stop` lets the photos being read finish, then returns. Results are
/// saved one by one, so even a crash loses only the photos being read, and they
/// stay pending for the next scan.
pub fn process_pending(
    store: &Store,
    location: &Location,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<ProcessingSummary, ScanError> {
    let pending = store.pending(&location.root_name, MediaKind::Photo)?;
    let worker = Worker {
        location,
        thumbnails: ThumbnailCache::new(&location.data_dir),
        known: store.missing_photo_details(&location.root_name)?,
    };
    let next = AtomicUsize::new(0);
    // Bounded, so that decoded photos cannot pile up in memory.
    let (sender, receiver) = mpsc::sync_channel(MAX_WORKERS);

    // Workers read and decode; only this thread writes to the index.
    thread::scope(|scope| {
        for _ in 0..worker_count() {
            let sender = sender.clone();
            let (pending, next, worker) = (&pending, &next, &worker);
            scope.spawn(move || {
                while !stop.load(Ordering::Relaxed)
                    && let Some(photo) = pending.get(next.fetch_add(1, Ordering::Relaxed))
                {
                    let outcome = worker.process(photo);
                    // The receiver is gone when recording stopped on an error.
                    if sender.send((photo, outcome)).is_err() {
                        break;
                    }
                }
            });
        }
        // Workers hold their own copies; the loop below ends when all are dropped.
        drop(sender);
        let mut summary = record(receiver, store, location, &mut |finished| {
            progress(finished, pending.len());
        })?;
        summary.remaining = pending.len() - summary.done - summary.failed - summary.postponed;
        Ok(summary)
    })
}

/// Half of the cores, to leave the machine usable during a scan.
fn worker_count() -> usize {
    let cores = thread::available_parallelism().map_or(1, usize::from);
    (cores / 2).clamp(1, MAX_WORKERS)
}

/// What every worker thread needs, shared and never modified.
struct Worker<'scan> {
    location: &'scan Location,
    thumbnails: ThumbnailCache,
    /// Photos currently missing, by hash: a new photo may be one of them.
    known: HashMap<String, PhotoDetails>,
}

impl Worker<'_> {
    fn process(&self, photo: &PendingFile) -> Outcome {
        let content = match originals::read(&self.location.root, &photo.path) {
            Ok(content) => content,
            Err(reason) => return Outcome::Unread(reason),
        };
        let hash = blake3::hash(&content);

        // Same content as a missing photo: decoding it again is pointless.
        if let Some(details) = self.known.get(hash.to_hex().as_str())
            && self.thumbnails.contains(&hash)
        {
            return Outcome::Done(hash, details.clone());
        }
        match media::analyse(&content) {
            Ok(analysed) => match self.thumbnails.save(&hash, &analysed.thumbnail) {
                Ok(()) => Outcome::Done(hash, analysed.details),
                Err(error) => Outcome::ThumbnailNotSaved(error),
            },
            Err(error) => Outcome::Failed(hash, error),
        }
    }
}

fn record(
    receiver: Receiver<(&PendingFile, Outcome)>,
    store: &Store,
    location: &Location,
    progress: &mut dyn FnMut(usize),
) -> Result<ProcessingSummary, ScanError> {
    let mut summary = ProcessingSummary::default();
    for (index, (photo, outcome)) in receiver.into_iter().enumerate() {
        match outcome {
            Outcome::Done(hash, details) => {
                summary.count_saved(&store.save_done(photo, &hash, Some(&details))?);
            }
            Outcome::Failed(hash, reason) => {
                store.save_failed(photo.id, &hash, &reason.to_string())?;
                summary.failed += 1;
            }
            Outcome::Unread(reason) => {
                // One bad file is normal; an unplugged disk must stop the scan
                // instead of reporting thousands of unreadable photos.
                location.check()?;
                store.save_issue(
                    &location.root_name,
                    photo.path.as_str(),
                    &reason.to_string(),
                )?;
                summary.postponed += 1;
            }
            Outcome::ThumbnailNotSaved(error) => return Err(ScanError::Thumbnail(error)),
        }
        progress(index + 1);
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::tests::Fixture;
    use crate::test_support::TestPhoto;

    fn process(fixture: &Fixture) -> Result<ProcessingSummary, ScanError> {
        process_pending(
            &fixture.store,
            &fixture.location(),
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
    }

    #[test]
    fn processes_each_photo_once() {
        let mut fixture = Fixture::new(&[]);
        let dated = TestPhoto::new(60, 40).taken("2019:07:14 10:30:00").jpeg();
        fixture.library.write("été/dated.jpg", &dated);
        fixture.library.write("copy.jpg", &dated);
        fixture
            .library
            .write("undated.jpg", &TestPhoto::new(50, 50).jpeg());
        let before = fixture.library.snapshot();

        fixture.inventory().unwrap();
        let mut steps = Vec::new();
        let stop = AtomicBool::new(false);
        let location = fixture.location();
        let summary = process_pending(&fixture.store, &location, &stop, &mut |done, total| {
            steps.push((done, total));
        })
        .unwrap();
        assert_eq!(summary.done, 3);
        assert_eq!(steps, [(1, 3), (2, 3), (3, 3)]);

        let photo = fixture.store.photo("été/dated.jpg");
        assert_eq!(photo.status, "done");
        assert_eq!(photo.taken_at.as_deref(), Some("2019-07-14T10:30:00"));
        assert_eq!(photo.taken_at_source.as_deref(), Some("exif"));
        assert_eq!(photo.hash, fixture.store.photo("copy.jpg").hash);
        assert_eq!(photo.hash.unwrap(), blake3::hash(&dated).to_hex().as_str());

        let undated = fixture.store.photo("undated.jpg");
        assert_eq!(undated.taken_at_source.as_deref(), Some("file"));
        assert_eq!(undated.taken_at.unwrap().len(), "2019-07-14T10:30:00".len());

        // Nothing left to do, and the originals have not changed.
        assert_eq!(fixture.inventory().unwrap().pending, 0);
        assert_eq!(process(&fixture).unwrap().done, 0);
        assert_eq!(fixture.library.snapshot(), before);
    }

    #[test]
    fn damaged_photo_is_reported_and_does_not_stop_the_others() {
        let mut fixture = Fixture::new(&["broken.jpg"]);
        fixture
            .library
            .write("good.jpg", &TestPhoto::new(60, 40).jpeg());
        fixture.inventory().unwrap();

        let summary = process(&fixture).unwrap();
        assert_eq!((summary.done, summary.failed), (1, 1));
        assert_eq!(fixture.problems()[0].path, "broken.jpg");
        // Still listed by a scan that does not read it again.
        fixture.inventory().unwrap();
        assert_eq!(process(&fixture).unwrap().failed, 0);
        assert_eq!(fixture.problems().len(), 1);
        assert_eq!(fixture.store.photo("broken.jpg").status, "failed");

        // Repaired file: seen as modified, then processed normally.
        fixture
            .library
            .write("broken.jpg", &TestPhoto::new(60, 40).jpeg());
        assert_eq!(fixture.inventory().unwrap().modified, 1);
        assert_eq!(process(&fixture).unwrap().done, 1);
        assert_eq!(fixture.store.photo("broken.jpg").status, "done");
        assert!(fixture.problems().is_empty());
    }

    #[test]
    fn photo_cut_short_is_processed_and_listed() {
        let mut fixture = Fixture::new(&[]);
        let mut content = TestPhoto::new(600, 400).jpeg();
        content.truncate(content.len() / 2);
        fixture.library.write("cut.jpg", &content);

        let summary = scan(&mut fixture);
        assert_eq!((summary.done, summary.failed), (1, 0));
        assert_eq!(fixture.problems()[0].path, "cut.jpg");
    }

    #[test]
    fn photo_gone_since_the_inventory_stays_pending() {
        let mut fixture = Fixture::new(&[]);
        for name in ["a.jpg", "b.jpg"] {
            fixture.library.write(name, &TestPhoto::new(60, 40).jpeg());
        }
        fixture.inventory().unwrap();
        fixture.library.rename("b.jpg", "b.away");

        let summary = process(&fixture).unwrap();
        assert_eq!((summary.done, summary.postponed), (1, 1));
        assert_eq!(fixture.store.photo("b.jpg").status, "pending");
        assert_eq!(fixture.problems()[0].path, "b.jpg");
    }

    #[test]
    fn unplugged_disk_stops_the_scan_without_failing_photos() {
        let mut fixture = Fixture::new(&[]);
        fixture
            .library
            .write("library/a.jpg", &TestPhoto::new(60, 40).jpeg());
        fixture.root = fixture.root.join("library");
        fixture.inventory().unwrap();
        let location = fixture.location();
        fixture.library.rename("library", "unplugged");

        let result = process_pending(
            &fixture.store,
            &location,
            &AtomicBool::new(false),
            &mut |_, _| {},
        );
        assert!(matches!(result, Err(ScanError::RootUnavailable { .. })));
        assert_eq!(fixture.store.photo("a.jpg").status, "pending");
    }

    #[test]
    fn stopped_scan_resumes_where_it_was() {
        const COUNT: usize = 20;
        let mut fixture = Fixture::new(&[]);
        for index in 0..COUNT {
            let photo = TestPhoto::new(60 + index as u32, 40).jpeg();
            fixture.library.write(&format!("{index}.jpg"), &photo);
        }
        fixture.inventory().unwrap();

        let stop = AtomicBool::new(false);
        let location = fixture.location();
        let first = process_pending(&fixture.store, &location, &stop, &mut |_, _| {
            stop.store(true, Ordering::Relaxed);
        })
        .unwrap();
        assert!(first.done >= 1 && first.remaining >= 1, "{first:?}");
        assert_eq!(first.done + first.remaining, COUNT);

        assert_eq!(fixture.inventory().unwrap().pending, first.remaining);
        let second = process(&fixture).unwrap();
        assert_eq!((second.done, second.remaining), (first.remaining, 0));
    }

    /// A library with one processed photo, `old/a.jpg`.
    fn library_with_one_photo() -> Fixture {
        let mut fixture = Fixture::new(&[]);
        let photo = TestPhoto::new(60, 40).taken("2019:07:14 10:30:00").jpeg();
        fixture.library.write("old/a.jpg", &photo);
        fixture
            .library
            .write("other.jpg", &TestPhoto::new(50, 50).jpeg());
        scan(&mut fixture);
        fixture
    }

    fn scan(fixture: &mut Fixture) -> ProcessingSummary {
        fixture.scan().processing
    }

    #[test]
    fn moved_or_renamed_photo_keeps_its_identity() {
        let mut fixture = library_with_one_photo();
        let original = fixture.store.photo("old/a.jpg");
        fixture.library.write("new/keep.txt", b"");

        for (from, to) in [("old/a.jpg", "new/a.jpg"), ("new/a.jpg", "new/b.jpg")] {
            fixture.library.rename(from, to);
            let summary = scan(&mut fixture);
            assert_eq!((summary.done, summary.moved), (1, 1));

            let moved = fixture.store.photo(to);
            assert_eq!(moved.id, original.id);
            assert_eq!(moved.taken_at, original.taken_at);
            assert_eq!((moved.status.as_str(), moved.missing), ("done", false));
        }
        let root = fixture.location().root_name;
        assert_eq!(fixture.store.missing_count(&root).unwrap(), 0);
        assert_eq!(fixture.store.photo_count(), 2);
        // Recognised at once by the next scan.
        assert_eq!(fixture.inventory().unwrap().unchanged, 2);
    }

    #[test]
    fn copy_is_not_a_move() {
        let mut fixture = library_with_one_photo();
        let original = fixture.store.photo("old/a.jpg");
        fixture.library.copy("old/a.jpg", "new/a.jpg");

        assert_eq!(scan(&mut fixture).moved, 0);
        assert_eq!(fixture.store.photo("old/a.jpg").id, original.id);
        assert_ne!(fixture.store.photo("new/a.jpg").id, original.id);
    }

    #[test]
    fn moved_photo_found_twice_is_moved_once() {
        let mut fixture = library_with_one_photo();
        fixture.library.copy("old/a.jpg", "new/a.jpg");
        fixture.library.rename("old/a.jpg", "new/b.jpg");

        let summary = scan(&mut fixture);
        assert_eq!((summary.done, summary.moved), (2, 1));
        assert_eq!(fixture.store.photo_count(), 3);
    }

    #[test]
    fn replaced_photo_keeps_its_own_identity() {
        let mut fixture = library_with_one_photo();
        let other = fixture.store.photo("other.jpg");
        fixture.library.rename("old/a.jpg", "other.jpg");

        assert_eq!(scan(&mut fixture).moved, 0);
        assert_eq!(fixture.store.photo("other.jpg").id, other.id);
        assert!(fixture.store.photo("old/a.jpg").missing);
    }

    #[test]
    fn moved_photo_gets_a_new_thumbnail_if_the_old_one_is_gone() {
        let mut fixture = library_with_one_photo();
        fixture.data.remove_folder("thumbnails");
        fixture.library.rename("old/a.jpg", "b.jpg");

        assert_eq!(scan(&mut fixture).moved, 1);
        let hash = fixture.store.photo("b.jpg").hash.unwrap();
        let hash = blake3::Hash::from_hex(hash).unwrap();
        assert!(ThumbnailCache::new(fixture.data.path()).contains(&hash));
    }
}
