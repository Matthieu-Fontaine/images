//! Looks for the position of each photo, reading only the header of its file.
//!
//! Separate from the processing, and before it: photos already processed do not
//! need to be decoded again, and the number of positions is known early even
//! when many photos are still waiting to be read.

use std::sync::atomic::{AtomicBool, Ordering};

use super::{Location, ScanError};
use crate::media;
use crate::originals::{self, IssueReason};
use crate::store::Store;

/// Returns how many photos are left for the next scan because `stop` was set.
///
/// Results are saved one by one, so an interruption loses nothing. A photo that
/// cannot be read stays unchecked, and the next scan tries again.
pub fn search_positions(
    store: &Store,
    location: &Location,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<usize, ScanError> {
    let unchecked = store.unchecked_positions(&location.root_name)?;
    for (index, photo) in unchecked.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Ok(unchecked.len() - index);
        }
        match originals::read_part(&location.root, &photo.path, media::position) {
            Ok(position) => store.save_position(photo.id, position)?,
            Err(reason) => {
                // One bad file is normal; an unplugged disk must stop the scan.
                location.check()?;
                // The processing will report a pending photo, and the inventory
                // has already reported one that is only in the cloud, or all
                // those of an unreadable folder.
                let (root, path) = (&location.root_name, photo.path.as_str());
                let reported = photo.pending || matches!(reason, IssueReason::NotDownloaded);
                if !reported && !store.has_issue(root, path)? {
                    store.save_issue(root, path, &reason.to_string())?;
                }
            }
        }
        progress(index + 1, unchecked.len());
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::tests::Fixture;
    use crate::store::PositionCounts;
    use crate::test_support::TestPhoto;

    fn located(width: u32) -> TestPhoto {
        TestPhoto::new(width, 40).position(-10.5, 20.25)
    }

    fn counts(fixture: &Fixture) -> PositionCounts {
        let location = fixture.location();
        fixture.store.position_counts(&location.root_name).unwrap()
    }

    /// `located`, `located_hidden` and `unchecked`, in this order.
    fn numbers(fixture: &Fixture) -> [u32; 3] {
        let counts = counts(fixture);
        [counts.located, counts.located_hidden, counts.unchecked]
    }

    fn search(fixture: &Fixture, stop: &AtomicBool) -> Result<usize, ScanError> {
        search_positions(&fixture.store, &fixture.location(), stop, &mut |_, _| {})
    }

    #[test]
    fn counts_photos_with_a_position_and_hidden_ones_apart() {
        let mut fixture = Fixture::new(&["broken.jpg", "film.mp4"]);
        let library = &fixture.library;
        library.write("a.jpg", &located(60).jpeg());
        library.write("sub/b.JPG", &located(61).jpeg());
        library.write("none.jpg", &TestPhoto::new(62, 40).jpeg());
        library.write(
            "unset.jpg",
            &TestPhoto::new(63, 40).position(0.0, 0.0).jpeg(),
        );
        library.write("phone.HEIC", &located(64).heic());
        library.write("other.heic", &TestPhoto::new(65, 40).heic());
        // A JPEG photo under the wrong name is displayed, so it counts as such.
        library.write("wrong.heic", &located(66).jpeg());
        library.write("wrong.jpg", &located(67).heic());
        let before = library.snapshot();

        // Known before the photos themselves are read.
        fixture.inventory().unwrap();
        assert_eq!(numbers(&fixture), [0, 0, 9]);
        search(&fixture, &AtomicBool::new(false)).unwrap();
        assert_eq!(numbers(&fixture), [3, 2, 0]);

        fixture.scan();
        assert_eq!(numbers(&fixture), [3, 2, 0]);
        assert_eq!(fixture.store.position("a.jpg"), Some((-10.5, 20.25)));
        assert_eq!(fixture.store.position("none.jpg"), None);
        assert_eq!(fixture.library.snapshot(), before);
    }

    #[test]
    fn an_existing_index_is_completed_without_new_thumbnails() {
        let mut fixture = Fixture::new(&[]);
        fixture.library.write("a.jpg", &located(60).jpeg());
        fixture
            .library
            .write("b.jpg", &TestPhoto::new(61, 40).jpeg());
        fixture.scan();
        fixture.store.forget_positions();
        // A scan that decoded the photos again would create it again.
        fixture.data.remove_folder("thumbnails");
        let before = fixture.library.snapshot();

        let summary = fixture.scan();
        assert_eq!(numbers(&fixture), [1, 0, 0]);
        assert_eq!(
            (summary.inventory.unchanged, summary.processing.done),
            (2, 0)
        );
        assert!(!fixture.data.path().join("thumbnails").exists());
        assert_eq!(fixture.library.snapshot(), before);
    }

    #[test]
    fn a_stopped_search_resumes_where_it_was() {
        let mut fixture = Fixture::new(&[]);
        for index in 0..5 {
            let photo = located(60 + index).jpeg();
            fixture.library.write(&format!("{index}.jpg"), &photo);
        }
        fixture.inventory().unwrap();

        let stop = AtomicBool::new(false);
        let mut steps = Vec::new();
        let remaining = search_positions(
            &fixture.store,
            &fixture.location(),
            &stop,
            &mut |finished, total| {
                steps.push((finished, total));
                stop.store(finished == 2, Ordering::Relaxed);
            },
        );
        assert_eq!(remaining.unwrap(), 3);
        assert_eq!(steps, [(1, 5), (2, 5)]);
        assert_eq!(numbers(&fixture), [2, 0, 3]);

        assert_eq!(search(&fixture, &AtomicBool::new(false)).unwrap(), 0);
        assert_eq!(numbers(&fixture), [5, 0, 0]);
    }

    #[test]
    fn a_moved_or_modified_photo_does_not_keep_an_old_answer() {
        let mut fixture = Fixture::new(&[]);
        fixture.library.write("a.jpg", &located(60).jpeg());
        fixture.library.write("b.jpg", &located(61).jpeg());
        fixture.scan();
        // As if the photo had gone missing before positions were looked for.
        fixture.store.forget_positions();
        fixture.library.rename("a.jpg", "moved.jpg");
        fixture
            .library
            .write("b.jpg", &TestPhoto::new(80, 40).jpeg());

        assert_eq!(fixture.scan().processing.moved, 1);
        assert_eq!(fixture.store.position("moved.jpg"), Some((-10.5, 20.25)));
        assert_eq!(fixture.store.position("b.jpg"), None);
        assert_eq!(numbers(&fixture), [1, 0, 0]);
    }

    #[test]
    fn a_photo_changed_since_the_inventory_is_corrected_by_the_next_scan() {
        let mut fixture = Fixture::new(&[]);
        fixture
            .library
            .write("a.jpg", &TestPhoto::new(60, 40).jpeg());
        fixture.inventory().unwrap();
        fixture.library.write("a.jpg", &located(90).jpeg());
        search(&fixture, &AtomicBool::new(false)).unwrap();

        fixture
            .library
            .write("a.jpg", &TestPhoto::new(120, 40).jpeg());
        fixture.scan();
        assert_eq!(numbers(&fixture), [0, 0, 0]);
        assert_eq!(fixture.store.position("a.jpg"), None);
    }

    #[test]
    fn an_unreadable_photo_is_named_once_and_tried_again() {
        let mut fixture = Fixture::new(&[]);
        fixture.library.write("a.jpg", &located(60).jpeg());
        fixture.library.write("b.jpg", &located(61).jpeg());
        fixture.scan();
        fixture.store.forget_positions();

        #[cfg(windows)]
        let lock = fixture.library.lock("a.jpg");
        #[cfg(unix)]
        fixture.library.set_mode("a.jpg", 0o000);
        fixture.scan();
        #[cfg(windows)]
        drop(lock);
        #[cfg(unix)]
        fixture.library.set_mode("a.jpg", 0o644);

        assert_eq!(numbers(&fixture), [1, 0, 1]);
        let problems = fixture.problems();
        assert_eq!((problems.len(), problems[0].path.as_str()), (1, "a.jpg"));

        fixture.scan();
        assert_eq!(numbers(&fixture), [2, 0, 0]);
        assert!(fixture.problems().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_folder_is_reported_once_and_not_for_each_photo() {
        let mut fixture = Fixture::new(&[]);
        for name in ["a.jpg", "locked/b.jpg", "locked/sub/c.jpg"] {
            fixture.library.write(name, &located(60).jpeg());
        }
        fixture.scan();
        fixture.store.forget_positions();

        fixture.library.set_mode("locked", 0o000);
        fixture.scan();
        fixture.library.set_mode("locked", 0o755);

        let problems = fixture.problems();
        assert_eq!((problems.len(), problems[0].path.as_str()), (1, "locked"));
        assert_eq!(numbers(&fixture), [1, 0, 2]);
    }

    #[test]
    fn an_unplugged_disk_stops_the_search() {
        let mut fixture = Fixture::new(&[]);
        fixture.library.write("library/a.jpg", &located(60).jpeg());
        fixture.root = fixture.root.join("library");
        fixture.inventory().unwrap();
        let location = fixture.location();
        fixture.library.rename("library", "unplugged");

        let stop = AtomicBool::new(false);
        let result = search_positions(&fixture.store, &location, &stop, &mut |_, _| {});
        assert!(matches!(result, Err(ScanError::RootUnavailable { .. })));
        let counts = fixture.store.position_counts(&location.root_name).unwrap();
        assert_eq!(counts.unchecked, 1);
    }
}
