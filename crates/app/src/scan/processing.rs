//! Second phase of a scan: reads each pending photo, once.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::{io, thread};

use super::{Location, ScanError};
use crate::media::{self, AnalysedPhoto, MediaError};
use crate::originals::{self, Issue, IssueReason};
use crate::store::{PendingPhoto, Store};
use crate::thumbnails::ThumbnailCache;

/// More threads would use more memory and slow down hard disks.
const MAX_WORKERS: usize = 4;

#[derive(Debug, Default)]
pub struct ProcessingSummary {
    pub done: usize,
    /// Photos whose content cannot be decoded. Not retried until they change.
    pub failed: Vec<FailedPhoto>,
    /// Photos that could not be read this time. The next scan retries them.
    pub postponed: Vec<Issue>,
}

#[derive(Debug)]
pub struct FailedPhoto {
    pub path: String,
    pub reason: MediaError,
}

enum Outcome {
    Done(blake3::Hash, AnalysedPhoto),
    Failed(blake3::Hash, MediaError),
    Unread(IssueReason),
    ThumbnailNotSaved(io::Error),
}

/// Processes every pending photo, calling `progress(finished, total)` after each.
///
/// Results are saved one by one: an interruption loses at most the photos being
/// read at that moment, and they stay pending.
pub fn process_pending(
    store: &Store,
    location: &Location,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<ProcessingSummary, ScanError> {
    let pending = store.pending_photos(&location.root_name)?;
    let thumbnails = ThumbnailCache::new(&location.data_dir);
    let next = AtomicUsize::new(0);
    // Bounded, so that decoded photos cannot pile up in memory.
    let (sender, receiver) = mpsc::sync_channel(MAX_WORKERS);

    // Workers read and decode; only this thread writes to the index.
    thread::scope(|scope| {
        for _ in 0..worker_count() {
            let sender = sender.clone();
            let (pending, next, thumbnails) = (&pending, &next, &thumbnails);
            scope.spawn(move || {
                while let Some(photo) = pending.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let outcome = process(photo, location, thumbnails);
                    // The receiver is gone when recording stopped on an error.
                    if sender.send((photo, outcome)).is_err() {
                        break;
                    }
                }
            });
        }
        // Workers hold their own copies; the loop below ends when all are dropped.
        drop(sender);
        record(receiver, store, location, &mut |finished| {
            progress(finished, pending.len());
        })
    })
}

/// Half of the cores, to leave the machine usable during a scan.
fn worker_count() -> usize {
    let cores = thread::available_parallelism().map_or(1, usize::from);
    (cores / 2).clamp(1, MAX_WORKERS)
}

fn process(photo: &PendingPhoto, location: &Location, thumbnails: &ThumbnailCache) -> Outcome {
    let content = match originals::read(&location.root, &photo.path) {
        Ok(content) => content,
        Err(reason) => return Outcome::Unread(reason),
    };
    let hash = blake3::hash(&content);
    match media::analyse(&content) {
        Ok(analysed) => match thumbnails.save(&hash, &analysed.thumbnail) {
            Ok(()) => Outcome::Done(hash, analysed),
            Err(error) => Outcome::ThumbnailNotSaved(error),
        },
        Err(error) => Outcome::Failed(hash, error),
    }
}

fn record(
    receiver: Receiver<(&PendingPhoto, Outcome)>,
    store: &Store,
    location: &Location,
    progress: &mut dyn FnMut(usize),
) -> Result<ProcessingSummary, ScanError> {
    let mut summary = ProcessingSummary::default();
    for (index, (photo, outcome)) in receiver.into_iter().enumerate() {
        let path = photo.path.to_string();
        match outcome {
            Outcome::Done(hash, analysed) => {
                store.save_done(photo.id, &hash, &analysed)?;
                summary.done += 1;
            }
            Outcome::Failed(hash, reason) => {
                store.save_failed(photo.id, &hash, &reason.to_string())?;
                summary.failed.push(FailedPhoto { path, reason });
            }
            Outcome::Unread(reason) => {
                // One bad file is normal; an unplugged disk must stop the scan
                // instead of reporting thousands of unreadable photos.
                location.check()?;
                summary.postponed.push(Issue { path, reason });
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
        process_pending(&fixture.store, &fixture.location(), &mut |_, _| {})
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
        let summary = process_pending(&fixture.store, &fixture.location(), &mut |done, total| {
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
        assert_eq!((summary.done, summary.failed.len()), (1, 1));
        assert_eq!(summary.failed[0].path, "broken.jpg");
        assert_eq!(fixture.store.photo("broken.jpg").status, "failed");

        // Repaired file: seen as modified, then processed normally.
        fixture
            .library
            .write("broken.jpg", &TestPhoto::new(60, 40).jpeg());
        assert_eq!(fixture.inventory().unwrap().modified, 1);
        assert_eq!(process(&fixture).unwrap().done, 1);
        assert_eq!(fixture.store.photo("broken.jpg").status, "done");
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
        assert_eq!((summary.done, summary.postponed.len()), (1, 1));
        assert_eq!(fixture.store.photo("b.jpg").status, "pending");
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

        let result = process_pending(&fixture.store, &location, &mut |_, _| {});
        assert!(matches!(result, Err(ScanError::RootUnavailable { .. })));
        assert_eq!(fixture.store.photo("a.jpg").status, "pending");
    }
}
