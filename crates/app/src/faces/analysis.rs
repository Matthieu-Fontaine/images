//! Looks for the faces of the photos that have not been analysed yet, then puts
//! together those that look like the same person.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use photo_core::face_grouping::group_faces;
use serde::Serialize;

use super::groups::Portrait;
use super::store::Result as FaceResult;
use super::{Face, FaceFinder, FaceStore, FaceStoreError};
use crate::photo_analysis::{self, RunError, Skipped};
use crate::scan::Location;
use crate::store::Store;

/// How far the analysis of the library has got. Identical copies count once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct FaceCounts {
    pub analysed: usize,
    pub remaining: usize,
    /// Among the photos still in the library, as are the next ones.
    pub faces: usize,
    /// Groups of at least two faces.
    pub groups: usize,
    /// Faces of someone seen in a single photo.
    pub alone: usize,
    /// Faces not compared with the others yet.
    pub waiting: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    /// During this analysis only.
    pub analysed: usize,
    pub faces: usize,
    /// Tried again by the next analysis.
    pub skipped: Vec<Skipped>,
    /// Stopped by the user before the end.
    pub stopped: bool,
}

/// `photos` are those of the library; `faces` is `None` before any analysis.
pub fn counts(photos: &[blake3::Hash], faces: Option<&FaceStore>) -> FaceResult<FaceCounts> {
    let known = faces
        .map(FaceStore::analysed)
        .transpose()?
        .unwrap_or_default();
    let mut counts = FaceCounts::default();
    let mut groups: HashMap<i64, usize> = HashMap::new();
    for photo in photos {
        match known.get(photo) {
            Some(faces) => {
                counts.analysed += 1;
                counts.faces += faces.len();
                counts.waiting += faces.iter().filter(|group| group.is_none()).count();
                for group in faces.iter().flatten() {
                    *groups.entry(*group).or_default() += 1;
                }
            }
            None => counts.remaining += 1,
        }
    }
    counts.alone = groups.values().filter(|faces| **faces == 1).count();
    counts.groups = groups.len() - counts.alone;
    Ok(counts)
}

/// Keeps the photos to analyse, in the same order.
pub fn remaining(
    mut photos: Vec<blake3::Hash>,
    faces: &FaceStore,
) -> FaceResult<Vec<blake3::Hash>> {
    let known = faces.analysed()?;
    photos.retain(|photo| !known.contains_key(photo));
    Ok(photos)
}

/// How far an analysis has got.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Progress {
    pub finished: usize,
    pub faces: usize,
    /// The largest face of the latest photo that had one, to show that the work
    /// goes on.
    pub latest: Option<Portrait>,
}

/// Works on `workers` photos at once, and calls `progress` after each of them.
#[expect(
    clippy::too_many_arguments,
    reason = "each is used once, by one caller"
)]
pub fn analyse(
    store: &Store,
    faces: &mut FaceStore,
    location: &Location,
    photos: &[blake3::Hash],
    finder: &dyn FaceFinder,
    workers: usize,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<Report, RunError<FaceStoreError>> {
    // Cells, because both closures below need these.
    let (analysed, found) = (Cell::new(0), Cell::new(0));
    let latest = RefCell::new(None);
    let run = photo_analysis::run(
        store,
        location,
        photos,
        workers,
        stop,
        |pixels| finder.find(pixels),
        |photo, answer| -> FaceResult<()> {
            faces.save(photo, &answer)?;
            analysed.set(analysed.get() + 1);
            found.set(found.get() + answer.len());
            let size = |face: &&Face| face.frame.width * face.frame.height;
            if let Some(face) = answer.iter().max_by(|a, b| size(a).total_cmp(&size(b))) {
                latest.replace(Some(Portrait::of(photo, face.frame)));
            }
            Ok(())
        },
        &mut |finished| {
            progress(Progress {
                finished,
                faces: found.get(),
                latest: latest.borrow().clone(),
            });
        },
    )?;
    Ok(Report {
        analysed: analysed.get(),
        faces: found.get(),
        skipped: run.skipped,
        stopped: run.stopped,
    })
}

/// Finds the group of the faces that have none. Returns `false` if it was
/// stopped before the end: nothing is saved, and the next call starts again.
pub fn group(faces: &mut FaceStore, stop: &AtomicBool) -> FaceResult<bool> {
    // Done again if the user has corrected groups meanwhile: what they said must
    // be taken into account, and never undone.
    loop {
        let version = faces.version()?;
        let known = faces.known_groups()?;
        let (ids, to_group) = faces.faces_to_group()?;
        let Some(groups) = group_faces(&to_group, &known, &|| stop.load(Ordering::Relaxed)) else {
            return Ok(false);
        };
        let mut changed = Vec::new();
        let mut joined = Vec::new();
        for ((id, face), group) in ids.into_iter().zip(&to_group).zip(groups) {
            if face.group == Some(group) {
                continue;
            }
            changed.push((id, group));
            joined.extend(face.group.map(|before| (before, group)));
        }
        joined.sort_unstable();
        joined.dedup();
        if faces.save_groups(changed.into_iter(), &joined, version)? {
            return Ok(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::tests::FakeFinder;
    use crate::scan::tests::Fixture;
    use crate::test_support::TestPhoto;

    fn contents(fixture: &Fixture) -> Vec<blake3::Hash> {
        let location = fixture.location();
        fixture.store.photo_contents(location.root_name()).unwrap()
    }

    /// Analyses what remains, asking to stop after `limit` photos.
    fn analyse_some(fixture: &Fixture, limit: usize) -> Report {
        let location = fixture.location();
        let mut faces = FaceStore::open(fixture.data.path()).unwrap();
        let photos = remaining(contents(fixture), &faces).unwrap();
        let stop = AtomicBool::new(false);
        analyse(
            &fixture.store,
            &mut faces,
            &location,
            &photos,
            &FakeFinder,
            // One at a time, to stop after an exact number.
            1,
            &stop,
            &mut |progress| stop.store(progress.finished == limit, Ordering::Relaxed),
        )
        .unwrap()
    }

    fn analyse_all(fixture: &Fixture) -> Report {
        analyse_some(fixture, usize::MAX)
    }

    /// `analysed`, `remaining` and `faces`, in this order.
    fn numbers(fixture: &Fixture) -> [usize; 3] {
        let faces = FaceStore::open_existing(fixture.data.path()).unwrap();
        let counts = counts(&contents(fixture), faces.as_ref()).unwrap();
        [counts.analysed, counts.remaining, counts.faces]
    }

    fn photo(width: u32) -> Vec<u8> {
        TestPhoto::new(width, 40).jpeg()
    }

    #[test]
    fn each_content_is_analysed_once_and_no_photo_changes() {
        let mut fixture = Fixture::new(&["broken.jpg", "film.mp4"]);
        fixture.library.write("one.jpg", &photo(100));
        fixture.library.write("Été/copy.jpg", &photo(100));
        fixture.library.write("two.jpg", &photo(200));
        fixture.library.write("none.jpg", &photo(60));
        fixture.scan();
        let before = fixture.library.snapshot();
        assert_eq!(numbers(&fixture), [0, 3, 0]);
        assert_eq!(fixture.library.snapshot(), before);

        let report = analyse_all(&fixture);
        assert_eq!((report.analysed, report.faces), (3, 3));
        assert_eq!(report.skipped, []);
        assert_eq!(numbers(&fixture), [3, 0, 3]);
        assert_eq!(analyse_all(&fixture), Report::default());

        assert_eq!(fixture.library.snapshot(), before);
    }

    #[test]
    fn new_faces_join_the_groups_already_made() {
        let mut fixture = Fixture::new(&[]);
        // One face on each, all alike, and two on the last.
        fixture.library.write("a.jpg", &photo(100));
        fixture.library.write("b.jpg", &photo(101));
        fixture.library.write("two.jpg", &photo(200));
        fixture.scan();
        analyse_all(&fixture);
        // `groups` and `alone`, in this order.
        let numbers = || {
            let faces = FaceStore::open_existing(fixture.data.path()).unwrap();
            let counts = counts(&contents(&fixture), faces.as_ref()).unwrap();
            [counts.groups, counts.alone]
        };
        assert_eq!(numbers(), [0, 0]);

        let mut faces = FaceStore::open(fixture.data.path()).unwrap();
        assert!(!group(&mut faces, &AtomicBool::new(true)).unwrap());
        assert_eq!(numbers(), [0, 0]);
        assert!(group(&mut faces, &AtomicBool::new(false)).unwrap());
        // The faces of the last photo cannot be the same person.
        assert_eq!(numbers(), [1, 1]);

        let before = faces.analysed().unwrap();
        let new = blake3::hash(b"new");
        faces.save(&new, &[crate::faces::tests::face(0.3)]).unwrap();
        assert!(group(&mut faces, &AtomicBool::new(false)).unwrap());
        let mut after = faces.analysed().unwrap();
        assert!(
            before
                .values()
                .flatten()
                .any(|group| *group == after[&new][0])
        );
        after.remove(&new);
        assert_eq!(after, before);
    }

    #[test]
    fn a_moved_photo_is_not_analysed_again_and_an_edited_one_is() {
        let mut fixture = Fixture::new(&[]);
        fixture.library.write("moved.jpg", &photo(100));
        fixture.library.write("edited.jpg", &photo(200));
        fixture.scan();
        analyse_all(&fixture);

        fixture.library.write("Été/renamed.jpg", b"");
        fixture.library.rename("moved.jpg", "Été/renamed.jpg");
        fixture.library.write("edited.jpg", &photo(300));
        fixture.scan();
        assert_eq!(numbers(&fixture), [1, 1, 1]);
        assert_eq!(analyse_all(&fixture).faces, 3);
        // The two faces of the old version are no longer counted.
        assert_eq!(numbers(&fixture), [2, 0, 4]);
    }

    #[test]
    fn a_stopped_analysis_resumes_where_it_was() {
        let mut fixture = Fixture::new(&[]);
        for index in 0..5 {
            fixture
                .library
                .write(&format!("{index}.jpg"), &photo(100 + index));
        }
        fixture.scan();

        let report = analyse_some(&fixture, 2);
        assert!(report.stopped);
        assert_eq!(report.analysed, 2);
        assert_eq!(numbers(&fixture), [2, 3, 2]);

        let report = analyse_all(&fixture);
        assert!(!report.stopped);
        assert_eq!(report.analysed, 3);
    }

    #[test]
    fn a_photo_that_fails_is_reported_and_does_not_stop_the_others() {
        let mut fixture = Fixture::new(&[]);
        fixture.library.write("a edited.jpg", &photo(100));
        fixture.library.write("b removed.jpg", &photo(101));
        fixture
            .library
            .write("c refused.jpg", &photo(FakeFinder::REFUSED));
        fixture
            .library
            .write("d crash.jpg", &photo(FakeFinder::CRASHES));
        fixture.library.write("e good.jpg", &photo(102));
        fixture.scan();
        // After the scan, so that the index does not know.
        fixture.library.write("a edited.jpg", &photo(103));
        fixture.library.rename("b removed.jpg", "b.away");

        let report = analyse_all(&fixture);
        let paths: Vec<_> = report
            .skipped
            .iter()
            .map(|photo| photo.path.as_str())
            .collect();
        let expected = [
            "a edited.jpg",
            "b removed.jpg",
            "c refused.jpg",
            "d crash.jpg",
        ];
        assert_eq!(paths, expected);
        assert_eq!(report.skipped[0].reason, "modifié depuis le dernier scan");
        assert_eq!(report.analysed, 1);
        assert_eq!(numbers(&fixture), [1, 4, 1]);
    }

    #[test]
    fn an_unplugged_disk_stops_everything() {
        let mut fixture = Fixture::new(&[]);
        fixture.library.write("photos/a.jpg", &photo(100));
        fixture.library.write("photos/b.jpg", &photo(101));
        fixture.root = fixture.library.path().join("photos");
        fixture.scan();
        let location = fixture.location();
        let mut faces = FaceStore::open(fixture.data.path()).unwrap();
        let photos = contents(&fixture);
        fixture.library.rename("photos", "unplugged");

        let result = analyse(
            &fixture.store,
            &mut faces,
            &location,
            &photos,
            &FakeFinder,
            3,
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert!(matches!(result, Err(RunError::Library(_))));
        assert!(faces.analysed().unwrap().is_empty());
    }
}
