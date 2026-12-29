//! Last phase of a scan: asks FFmpeg for the date, the duration and an image of
//! each video.
//!
//! Separate from the hashes, which need no other program: FFmpeg can be installed
//! later, and the next scan then completes the videos without reading them whole.

use std::sync::atomic::{AtomicBool, Ordering};

use super::{Location, ScanError};
use crate::ffmpeg::{VideoReader, VideoReaderError};
use crate::media;
use crate::originals;
use crate::store::{Store, UncheckedVideo, VideoDetails};
use crate::thumbnails::ThumbnailCache;

/// Describes the videos not looked at yet, one at a time, and returns how many
/// are left because the scan was stopped.
pub fn describe_videos(
    store: &Store,
    location: &Location,
    reader: &dyn VideoReader,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<usize, ScanError> {
    let videos = store.unchecked_videos(&location.root_name)?;
    let thumbnails = ThumbnailCache::new(&location.data_dir);
    for (index, video) in videos.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Ok(videos.len() - index);
        }
        let report =
            |reason: String| store.save_issue(&location.root_name, video.path.as_str(), &reason);
        match originals::unchanged_file(&location.root, &video.path, video.stamp) {
            Err(reason) => {
                // One absent file is normal; an unplugged disk must stop the scan.
                location.check()?;
                report(reason.to_string())?;
            }
            Ok(file) => match reader.read(&file, stop) {
                Ok(content) => {
                    // A disk unplugged meanwhile must not pass for a bad video.
                    if content.image.is_none() {
                        location.check()?;
                    }
                    let has_thumbnail = save_thumbnail(&thumbnails, video, content.image)?;
                    store.save_video_details(
                        video.id,
                        &VideoDetails {
                            recorded: content.recorded,
                            duration_ms: content.duration_ms,
                            has_thumbnail,
                        },
                    )?;
                }
                Err(VideoReaderError::Stopped) => return Ok(videos.len() - index),
                Err(error @ VideoReaderError::NotStarted(_)) => {
                    // It would be the same for all the others.
                    report(error.to_string())?;
                    return Ok(0);
                }
            },
        }
        progress(index + 1, videos.len());
    }
    Ok(0)
}

/// Whether the video now has a thumbnail.
fn save_thumbnail(
    thumbnails: &ThumbnailCache,
    video: &UncheckedVideo,
    image: Option<Vec<u8>>,
) -> Result<bool, ScanError> {
    let Some(analysed) = image.and_then(|image| media::analyse(&image).ok()) else {
        return Ok(false);
    };
    thumbnails
        .save(&video.hash, &analysed.thumbnail)
        .map_err(ScanError::Thumbnail)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io;
    use std::path::Path;

    use photo_core::recorded_date::RecordedDate;

    use super::*;
    use crate::ffmpeg::VideoContent;
    use crate::scan::tests::Fixture;
    use crate::store::GalleryPhoto;
    use crate::test_support::png;

    /// Answers without opening anything, and remembers what it was asked.
    #[derive(Default)]
    struct FakeReader {
        asked: RefCell<Vec<String>>,
        not_started: bool,
    }

    impl VideoReader for FakeReader {
        fn read(&self, video: &Path, _: &AtomicBool) -> Result<VideoContent, VideoReaderError> {
            let name = video.file_name().unwrap().to_str().unwrap().to_owned();
            let is_broken = name.starts_with("broken");
            self.asked.borrow_mut().push(name);
            if self.not_started {
                return Err(VideoReaderError::NotStarted(io::Error::other("absent")));
            }
            if is_broken {
                return Ok(VideoContent::default());
            }
            Ok(VideoContent {
                recorded: RecordedDate::parse("2021-07-14T10:30:00+0200"),
                duration_ms: Some(65_000),
                image: Some(png(40, 20, [255, 0, 0, 255])),
            })
        }
    }

    fn describe(fixture: &Fixture, reader: &FakeReader, stop: bool) -> usize {
        let stop = AtomicBool::new(stop);
        describe_videos(
            &fixture.store,
            &fixture.location(),
            reader,
            &stop,
            &mut |_, _| {},
        )
        .unwrap()
    }

    fn shown(fixture: &Fixture) -> Vec<GalleryPhoto> {
        let root = fixture.location().root_name().to_owned();
        fixture.store.photos_of_folder(&root, "").unwrap()
    }

    #[test]
    fn a_video_already_hashed_receives_its_details_once() {
        let mut fixture = Fixture::new(&["a.mp4"]);
        fixture.library.write("broken.avi", b"broken");
        let before = fixture.library.snapshot();
        // Without FFmpeg.
        fixture.scan();
        assert!(shown(&fixture).iter().all(|video| !video.has_thumbnail));

        let reader = FakeReader::default();
        assert_eq!(describe(&fixture, &reader, false), 0);
        // Not asked again, even about the one that cannot be read.
        assert_eq!(describe(&fixture, &reader, false), 0);
        assert_eq!(*reader.asked.borrow(), ["a.mp4", "broken.avi"]);

        // Most recent first: the broken one has the date of its file, today.
        let [broken, video] = shown(&fixture).try_into().unwrap();
        assert!(broken.date_is_estimated && !broken.has_thumbnail);
        assert_eq!(video.taken_at, "2021-07-14T10:30:00");
        assert_eq!(video.duration_ms, Some(65_000));
        assert!(!video.date_is_estimated && video.has_thumbnail);
        let thumbnails = ThumbnailCache::new(fixture.data.path());
        let hash = blake3::Hash::from_hex(&video.hash).unwrap();
        assert!(thumbnails.contains(&hash));
        assert_eq!(fixture.library.snapshot(), before);
    }

    #[test]
    fn a_moved_video_keeps_its_details_and_a_modified_one_loses_them() {
        let mut fixture = Fixture::new(&["a.mp4"]);
        fixture.scan();
        let reader = FakeReader::default();
        describe(&fixture, &reader, false);

        fixture.library.rename("a.mp4", "b.mp4");
        assert_eq!(fixture.scan().videos.moved, 1);
        let video = shown(&fixture).remove(0);
        assert_eq!((video.path.as_str(), video.has_thumbnail), ("b.mp4", true));
        assert_eq!(video.taken_at, "2021-07-14T10:30:00");
        assert_eq!(video.duration_ms, Some(65_000));
        describe(&fixture, &reader, false);
        assert_eq!(reader.asked.borrow().len(), 1);

        fixture.library.write("b.mp4", b"edited");
        fixture.scan();
        let video = shown(&fixture).remove(0);
        assert!(video.date_is_estimated && !video.has_thumbnail);
        assert_eq!(video.duration_ms, None);
        describe(&fixture, &reader, false);
        assert_eq!(reader.asked.borrow().len(), 2);
    }

    #[test]
    fn a_video_described_in_another_library_is_asked_again_only_without_its_image() {
        let mut fixture = Fixture::new(&["one/a.mp4", "one/two/a.mp4"]);
        fixture.scan();
        let reader = FakeReader::default();
        describe(&fixture, &reader, false);
        assert_eq!(reader.asked.borrow().len(), 2);

        fixture.root = fixture.library.path().join("one");
        fixture.scan();
        describe(&fixture, &reader, false);
        assert_eq!(reader.asked.borrow().len(), 2);
        let video = shown(&fixture).remove(0);
        assert_eq!(video.taken_at, "2021-07-14T10:30:00");
        assert_eq!(video.duration_ms, Some(65_000));
        assert!(!video.date_is_estimated && video.has_thumbnail);

        // Its hash is still known: only FFmpeg has to look at it.
        fixture.data.remove_folder("thumbnails");
        fixture.root = fixture.library.path().join("one/two");
        fixture.scan();
        assert!(!shown(&fixture)[0].has_thumbnail);
        describe(&fixture, &reader, false);
        assert_eq!(reader.asked.borrow().len(), 3);
        assert!(shown(&fixture)[0].has_thumbnail);
    }

    #[test]
    fn what_is_not_done_is_left_for_the_next_scan() {
        let mut fixture = Fixture::new(&["a.mp4"]);
        fixture.library.write("b.mp4", b"another");
        fixture.scan();
        assert_eq!(describe(&fixture, &FakeReader::default(), true), 2);

        // A broken installation is reported once, and is not the videos' fault.
        let broken = FakeReader {
            not_started: true,
            ..FakeReader::default()
        };
        describe(&fixture, &broken, false);
        assert_eq!(broken.asked.borrow().len(), 1);
        assert!(fixture.problems()[0].reason.contains("FFmpeg"));

        // Changed since the inventory: FFmpeg would describe another video.
        fixture.library.write("b.mp4", b"edited meanwhile");
        let reader = FakeReader::default();
        describe(&fixture, &reader, false);
        assert_eq!(*reader.asked.borrow(), ["a.mp4"]);
        let root = fixture.location().root_name().to_owned();
        assert_eq!(fixture.store.unchecked_videos(&root).unwrap().len(), 1);
    }
}
