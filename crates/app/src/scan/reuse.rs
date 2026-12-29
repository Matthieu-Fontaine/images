//! Between the inventory and the reading: takes what is already known about the
//! new files from the libraries that contain this one, or are inside it.
//!
//! No original is opened. What cannot be reused stays pending, and is read.

use std::sync::atomic::{AtomicBool, Ordering};

use photo_core::media_kind::MediaKind;

use super::processing::ProcessingSummary;
use super::{Location, ScanError};
use crate::store::{ReadResult, Store};
use crate::thumbnails::ThumbnailCache;

/// Files that did not have to be read.
#[derive(Debug, Default)]
pub struct Reused {
    pub photos: ProcessingSummary,
    pub videos: ProcessingSummary,
}

pub fn reuse_other_libraries(
    store: &Store,
    location: &Location,
    stop: &AtomicBool,
) -> Result<Reused, ScanError> {
    let thumbnails = ThumbnailCache::new(&location.data_dir);
    let mut reused = Reused::default();
    for overlap in store.overlaps(&location.root_name)? {
        // Asked again for each library: the previous one may have left nothing.
        for known in store.already_read(&location.root_name, &overlap)? {
            if stop.load(Ordering::Relaxed) {
                return Ok(reused);
            }
            let with_video_details = match known.result {
                // Reading the photo again will make its thumbnail again.
                ReadResult::Photo(_) if !thumbnails.contains(&known.hash) => continue,
                // For a video, FFmpeg is enough: no need to read gigabytes.
                ReadResult::Video { has_thumbnail } => {
                    !has_thumbnail || thumbnails.contains(&known.hash)
                }
                ReadResult::Photo(_) | ReadResult::Failed(_) => false,
            };
            let summary = match known.kind {
                MediaKind::Photo => &mut reused.photos,
                MediaKind::Video => &mut reused.videos,
            };
            match store.save_already_read(&known, with_video_details)? {
                Some(saved) => summary.count_saved(&saved),
                None => summary.failed += 1,
            }
        }
    }
    Ok(reused)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::tests::Fixture;
    use crate::scan::{ScanSummary, take_inventory};
    use crate::test_support::TestPhoto;

    const DATE: u64 = 1_500_000_000;

    /// Writes a file whose size and date do not depend on `seed`.
    fn write(fixture: &Fixture, path: &str, seed: u8) {
        fixture.library.write(path, &[seed; 100]);
        fixture.library.set_modified(path, DATE);
    }

    fn write_photo(fixture: &Fixture, path: &str, width: u32) {
        let photo = TestPhoto::new(width, 40)
            .taken("2019:07:14 10:30:00")
            .position(-10.5, 20.25);
        fixture.library.write(path, &photo.jpeg());
    }

    fn scan_folder(fixture: &mut Fixture, folder: &str) -> ScanSummary {
        fixture.root = fixture.library.path().join(folder);
        fixture.scan()
    }

    /// Takes the inventory of a folder, then only reuses what is known.
    fn reuse(fixture: &mut Fixture, folder: &str) -> Reused {
        fixture.root = fixture.library.path().join(folder);
        let (location, stop) = (fixture.location(), AtomicBool::new(false));
        take_inventory(&mut fixture.store, &location, &stop, &mut |_| {}).unwrap();
        reuse_other_libraries(&fixture.store, &location, &stop).unwrap()
    }

    fn pending(fixture: &Fixture) -> usize {
        let root = fixture.location().root_name;
        [MediaKind::Photo, MediaKind::Video]
            .map(|kind| fixture.store.pending(&root, kind).unwrap().len())
            .iter()
            .sum()
    }

    #[test]
    fn a_folder_of_a_known_library_is_not_read_again() {
        let mut fixture = Fixture::new(&["elsewhere.jpg"]);
        write_photo(&fixture, "Été/sub/a.jpg", 60);
        write(&fixture, "Été/broken.jpg", 1);
        write(&fixture, "Été/film.mp4", 1);
        scan_folder(&mut fixture, "");
        // Only reading the files again would reveal this.
        write(&fixture, "Été/broken.jpg", 2);
        write(&fixture, "Été/film.mp4", 2);
        let before = fixture.library.snapshot();

        let reused = reuse(&mut fixture, "Été");
        assert_eq!((reused.photos.done, reused.photos.failed), (1, 1));
        assert_eq!(reused.videos.done, 1);
        assert_eq!(pending(&fixture), 0);

        let (above, inside) = (
            fixture.store.photo("Été/sub/a.jpg"),
            fixture.store.photo("sub/a.jpg"),
        );
        assert_ne!(above.id, inside.id);
        assert_eq!(
            (inside.status.as_str(), &inside.hash),
            ("done", &above.hash)
        );
        assert_eq!(inside.taken_at.as_deref(), Some("2019-07-14T10:30:00"));
        assert_eq!(inside.taken_at_source.as_deref(), Some("exif"));
        assert_eq!(fixture.store.position("sub/a.jpg"), Some((-10.5, 20.25)));
        for name in ["broken.jpg", "film.mp4"] {
            let (above, inside) = (
                fixture.store.photo(&format!("Été/{name}")),
                fixture.store.photo(name),
            );
            assert_eq!((inside.status, inside.hash), (above.status, above.hash));
        }
        assert_eq!(fixture.problems()[0].path, "broken.jpg");

        // Nothing is left for the rest of the scan, positions included.
        let root = fixture.location().root_name;
        assert!(fixture.store.unchecked_positions(&root).unwrap().is_empty());
        assert_eq!(fixture.library.snapshot(), before);
    }

    #[test]
    fn a_folder_already_known_is_not_read_again_with_the_one_above() {
        let mut fixture = Fixture::new(&[]);
        write_photo(&fixture, "2019/a.jpg", 60);
        write_photo(&fixture, "2020/a.jpg", 61);
        write_photo(&fixture, "a.jpg", 62);
        for folder in ["2019", "2020"] {
            scan_folder(&mut fixture, folder);
        }

        assert_eq!(reuse(&mut fixture, "").photos.done, 2);
        assert_eq!(pending(&fixture), 1);
        assert_ne!(
            fixture.store.photo("2019/a.jpg").hash,
            fixture.store.photo("2020/a.jpg").hash
        );
        // The report counts every new file, read or not.
        let mut fixture = Fixture::new(&[]);
        write_photo(&fixture, "2019/a.jpg", 60);
        write_photo(&fixture, "a.jpg", 62);
        scan_folder(&mut fixture, "2019");
        assert_eq!(scan_folder(&mut fixture, "").processing.done, 2);
    }

    #[test]
    fn a_file_changed_since_is_read() {
        let mut fixture = Fixture::new(&[]);
        write(&fixture, "sub/film.mp4", 1);
        write(&fixture, "sub/longer.mp4", 1);
        scan_folder(&mut fixture, "");
        fixture.library.set_modified("sub/film.mp4", DATE + 1);
        fixture.library.write("sub/longer.mp4", &[1; 101]);
        fixture.library.set_modified("sub/longer.mp4", DATE);

        assert_eq!(reuse(&mut fixture, "sub").videos.done, 0);
        assert_eq!(pending(&fixture), 2);
    }

    #[test]
    fn a_neighbour_with_a_similar_name_is_not_used() {
        let mut fixture = Fixture::new(&[]);
        write(&fixture, "all/film.mp4", 1);
        write(&fixture, "all2/film.mp4", 2);
        scan_folder(&mut fixture, "all");
        assert_eq!(reuse(&mut fixture, "all2").videos.done, 0);
        assert_eq!(pending(&fixture), 1);
    }

    #[test]
    fn a_photo_without_its_thumbnail_is_read() {
        let mut fixture = Fixture::new(&[]);
        write_photo(&fixture, "sub/a.jpg", 60);
        scan_folder(&mut fixture, "");
        fixture.data.remove_folder("thumbnails");

        assert_eq!(reuse(&mut fixture, "sub").photos.done, 0);
        assert_eq!(scan_folder(&mut fixture, "sub").processing.done, 1);
        let hash = fixture.store.photo("a.jpg").hash.unwrap();
        let hash = blake3::Hash::from_hex(hash).unwrap();
        assert!(ThumbnailCache::new(fixture.data.path()).contains(&hash));
    }

    #[test]
    fn a_photo_moved_in_the_other_library_keeps_its_identity() {
        let mut fixture = Fixture::new(&[]);
        write_photo(&fixture, "sub/old.jpg", 60);
        scan_folder(&mut fixture, "");
        scan_folder(&mut fixture, "sub");
        let original = fixture.store.photo("sub/old.jpg");
        fixture.library.rename("sub/old.jpg", "sub/new.jpg");
        scan_folder(&mut fixture, "sub");

        let reused = reuse(&mut fixture, "");
        assert_eq!((reused.photos.done, reused.photos.moved), (1, 1));
        let moved = fixture.store.photo("sub/new.jpg");
        assert_eq!((moved.id, moved.missing), (original.id, false));
        assert_eq!(fixture.store.position("sub/new.jpg"), Some((-10.5, 20.25)));
        // One row in each library.
        assert_eq!(fixture.store.photo_count(), 2);
    }

    #[test]
    fn a_stopped_scan_leaves_the_rest_pending() {
        let mut fixture = Fixture::new(&[]);
        write(&fixture, "sub/film.mp4", 1);
        scan_folder(&mut fixture, "");
        fixture.root = fixture.library.path().join("sub");
        fixture.inventory().unwrap();

        let (location, stop) = (fixture.location(), AtomicBool::new(true));
        let reused = reuse_other_libraries(&fixture.store, &location, &stop).unwrap();
        assert_eq!((reused.videos.done, pending(&fixture)), (0, 1));
    }
}
