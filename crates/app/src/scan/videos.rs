//! Last phase of a scan: computes the hash of each new video.
//!
//! Separate from the photos: a video can weigh several gigabytes, so it is read
//! block by block instead of being held in memory, and nothing is decoded.

use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};

use photo_core::media_kind::MediaKind;

use super::processing::ProcessingSummary;
use super::{Location, ScanError};
use crate::originals;
use crate::store::{Saved, Store};

/// How far the reading of the videos has got. Their sizes differ too much for
/// their number alone to tell how long is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoProgress {
    pub finished: usize,
    pub total: usize,
    pub bytes_read: u64,
    pub bytes_total: u64,
}

/// Reads every pending video, one at a time: a hard disk is slower when it has
/// to go back and forth between two large files.
///
/// Setting `stop` takes effect in the middle of a video, which stays pending and
/// is read from its beginning by the next scan. The others are already saved.
pub fn process_videos(
    store: &Store,
    location: &Location,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(VideoProgress),
) -> Result<ProcessingSummary, ScanError> {
    let pending = store.pending(&location.root_name, MediaKind::Video)?;
    let mut summary = ProcessingSummary::default();
    let mut state = VideoProgress {
        finished: 0,
        total: pending.len(),
        bytes_read: 0,
        bytes_total: pending.iter().map(|video| video.size).sum(),
    };

    for (index, video) in pending.iter().enumerate() {
        let before = state.bytes_read;
        let mut hasher = blake3::Hasher::new();
        let result = originals::read_blocks(&location.root, &video.path, |block| {
            if stop.load(Ordering::Relaxed) {
                return ControlFlow::Break(());
            }
            hasher.update(block);
            state.bytes_read += block.len() as u64;
            progress(state);
            ControlFlow::Continue(())
        });
        match result {
            Ok(ControlFlow::Break(())) => {
                summary.remaining = pending.len() - index;
                return Ok(summary);
            }
            // All empty files are identical, which would make them duplicates.
            Ok(ControlFlow::Continue(())) if hasher.count() == 0 => {
                store.save_failed(video.id, &hasher.finalize(), "vidéo vide (0 octet)")?;
                summary.failed += 1;
            }
            Ok(ControlFlow::Continue(())) => {
                if store.save_done(video, &hasher.finalize(), None)? == Saved::Moved {
                    summary.moved += 1;
                }
                summary.done += 1;
            }
            Err(reason) => {
                // One bad file is normal; an unplugged disk must stop the scan.
                location.check()?;
                store.save_issue(
                    &location.root_name,
                    video.path.as_str(),
                    &reason.to_string(),
                )?;
                summary.postponed += 1;
            }
        }
        // Exact again, even if the file could not be read to its end.
        state.bytes_read = before + video.size;
        state.finished = index + 1;
        progress(state);
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::originals::BLOCK_BYTES;
    use crate::scan::tests::Fixture;
    use crate::test_support::TestPhoto;

    /// Content that differs from one block to the next, larger than one block.
    fn video(seed: u8) -> Vec<u8> {
        (0..BLOCK_BYTES * 2 + 10)
            .map(|index| (index / 1000) as u8 ^ seed)
            .collect()
    }

    fn process(fixture: &Fixture, stop: &AtomicBool) -> Result<ProcessingSummary, ScanError> {
        process_videos(&fixture.store, &fixture.location(), stop, &mut |_| {})
    }

    #[test]
    fn hashes_each_video_once_and_leaves_it_unchanged() {
        let mut fixture = Fixture::new(&[]);
        fixture.library.write("Été/a.mp4", &video(1));
        fixture.library.write("b.MPG", b"short");
        let before = fixture.library.snapshot();

        let summary = fixture.scan();
        assert_eq!((summary.videos.done, summary.processing.done), (2, 0));
        let stored = fixture.store.photo("Été/a.mp4");
        assert_eq!(stored.status, "done");
        assert_eq!(stored.taken_at_source.as_deref(), Some("file"));
        assert_eq!(
            stored.hash.unwrap(),
            blake3::hash(&video(1)).to_hex().as_str()
        );

        let summary = fixture.scan();
        assert_eq!((summary.inventory.unchanged, summary.videos.done), (2, 0));
        assert_eq!(fixture.library.snapshot(), before);
    }

    #[test]
    fn progress_counts_the_bytes() {
        let mut fixture = Fixture::new(&[]);
        fixture.library.write("a.mp4", &video(1));
        fixture.library.write("b.mp4", b"short");
        fixture.inventory().unwrap();

        let mut steps = Vec::new();
        let stop = AtomicBool::new(false);
        process_videos(&fixture.store, &fixture.location(), &stop, &mut |step| {
            steps.push(step);
        })
        .unwrap();
        let bytes_total = video(1).len() as u64 + 5;
        assert_eq!(steps[0].finished, 0);
        assert_eq!(steps[0].bytes_read, BLOCK_BYTES as u64);
        assert!(steps.is_sorted_by_key(|step| step.bytes_read));
        let expected = VideoProgress {
            finished: 2,
            total: 2,
            bytes_read: bytes_total,
            bytes_total,
        };
        assert_eq!(steps.last(), Some(&expected));
    }

    #[test]
    fn stops_in_the_middle_of_a_video_and_resumes() {
        let mut fixture = Fixture::new(&[]);
        for (index, name) in ["a.mp4", "b.mp4", "c.mp4"].iter().enumerate() {
            fixture.library.write(name, &video(index as u8));
        }
        fixture.inventory().unwrap();

        let stop = AtomicBool::new(false);
        let location = fixture.location();
        let first = process_videos(&fixture.store, &location, &stop, &mut |step| {
            // Inside the second video.
            stop.store(step.bytes_read > video(0).len() as u64, Ordering::Relaxed);
        })
        .unwrap();
        assert_eq!((first.done, first.remaining), (1, 2));
        assert_eq!(fixture.store.photo("b.mp4").status, "pending");

        let second = process(&fixture, &AtomicBool::new(false)).unwrap();
        assert_eq!((second.done, second.remaining), (2, 0));
    }

    #[test]
    fn a_moved_video_keeps_its_identity() {
        let mut fixture = Fixture::new(&[]);
        fixture.library.write("old/a.mp4", &video(1));
        fixture.scan();
        let id = fixture.store.photo("old/a.mp4").id;

        fixture.library.write("new/keep.txt", b"");
        fixture.library.rename("old/a.mp4", "new/b.mp4");
        assert_eq!(fixture.scan().videos.moved, 1);
        assert_eq!(fixture.store.photo("new/b.mp4").id, id);
        assert_eq!(fixture.store.photo_count(), 1);
    }

    #[test]
    fn a_missing_video_does_not_disturb_the_photos() {
        // The details of missing photos are looked up, and a video has none.
        let mut fixture = Fixture::new(&[]);
        fixture.library.write("a.mp4", &video(1));
        fixture.scan();
        fixture.library.rename("a.mp4", "a.away");
        fixture
            .library
            .write("a.jpg", &TestPhoto::new(60, 40).jpeg());
        assert_eq!(fixture.scan().processing.done, 1);
        assert!(fixture.store.photo("a.mp4").missing);
    }

    #[test]
    fn empty_videos_are_a_problem_and_not_duplicates() {
        let mut fixture = Fixture::new(&[]);
        fixture.library.write("a.mp4", b"");
        fixture.library.write("b.mp4", b"");
        assert_eq!(fixture.scan().videos.failed, 2);
        assert_eq!(fixture.problems().len(), 2);
        let root = fixture.location().root_name().to_owned();
        assert!(fixture.store.duplicates(&root).unwrap().groups.is_empty());
    }

    #[test]
    fn a_video_gone_since_the_inventory_does_not_stop_the_others() {
        let mut fixture = Fixture::new(&["a.mp4", "b.mp4"]);
        fixture.inventory().unwrap();
        fixture.library.rename("a.mp4", "a.away");
        let summary = process(&fixture, &AtomicBool::new(false)).unwrap();
        assert_eq!((summary.done, summary.postponed), (1, 1));
        assert_eq!(fixture.store.photo("a.mp4").status, "pending");
        assert_eq!(fixture.problems()[0].path, "a.mp4");
    }

    #[test]
    fn an_unplugged_disk_stops_the_scan() {
        let mut fixture = Fixture::new(&["library/a.mp4"]);
        fixture.root = fixture.root.join("library");
        fixture.inventory().unwrap();
        let location = fixture.location();
        fixture.library.rename("library", "unplugged");

        let stop = AtomicBool::new(false);
        let result = process_videos(&fixture.store, &location, &stop, &mut |_| {});
        assert!(matches!(result, Err(ScanError::RootUnavailable { .. })));
        assert_eq!(fixture.store.photo("a.mp4").status, "pending");
    }
}
