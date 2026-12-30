//! What the interface shows of the groups of faces, and the names it gives them.

use std::collections::HashMap;

use photo_core::face::Frame;
use serde::{Deserialize, Serialize};

use super::FaceStore;
use super::store::{GroupedFace, Result};

/// Beyond, a larger face does not look better in the list.
const SHARP_SIDE: f32 = 200.0;

/// Longer names would be a mistake, such as a text pasted by accident.
const MAX_NAME_LENGTH: usize = 100;

/// A frame in shares of the sides of the upright photo, as sent to the page.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl From<Frame> for Area {
    fn from(frame: Frame) -> Self {
        Self {
            left: frame.left,
            top: frame.top,
            width: frame.width,
            height: frame.height,
        }
    }
}

impl From<Area> for Frame {
    fn from(area: Area) -> Self {
        Self {
            left: area.left,
            top: area.top,
            width: area.width,
            height: area.height,
        }
    }
}

/// A face to show.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Portrait {
    /// Hash of the photo.
    pub photo: String,
    pub frame: Area,
}

impl Portrait {
    pub fn of(photo: &blake3::Hash, frame: Frame) -> Self {
        Self {
            photo: photo.to_hex().to_string(),
            frame: frame.into(),
        }
    }
}

/// Faces that look like the same person. One alone is a group too.
#[derive(Debug, PartialEq, Serialize)]
pub struct FaceGroup {
    pub number: i64,
    pub name: Option<String>,
    /// Photos of the library. Identical copies count once.
    pub photos: usize,
    /// The face that stands for the group. `None` for someone who is only in other libraries: only their name matters
    /// then, because it is taken.
    pub portrait: Option<Portrait>,
}

/// Someone on a photo.
#[derive(Debug, PartialEq, Serialize)]
pub struct Person {
    /// Number of their group.
    pub number: i64,
    pub name: Option<String>,
    /// Where they are: once, except with a mirror or in a collage.
    pub frames: Vec<Area>,
}

/// Who is on this photo, from left to right. Nobody if it is not analysed yet.
pub fn people(photo: &blake3::Hash, store: &FaceStore) -> Result<Vec<Person>> {
    let mut names = store.names()?;
    let mut people: Vec<Person> = Vec::new();
    for face in store.faces_of_photo(photo)? {
        let frame = face.frame.into();
        match people.iter_mut().find(|person| person.number == face.group) {
            Some(person) => person.frames.push(frame),
            None => people.push(Person {
                number: face.group,
                name: names.remove(&face.group),
                frames: vec![frame],
            }),
        }
    }
    Ok(people)
}

/// Every group with a photo in the library or a name, the largest first.
/// `sizes` gives the width and height of each photo of the library.
pub fn groups(
    sizes: &HashMap<blake3::Hash, (u32, u32)>,
    store: &FaceStore,
) -> Result<Vec<FaceGroup>> {
    let mut names = store.names()?;
    let mut groups: Vec<FaceGroup> = Vec::new();
    let mut best = 0.0;
    let mut last_photo = None;
    // Those of one group follow one another, and those of one photo too.
    for face in store.grouped_faces()? {
        let Some(&size) = sizes.get(&face.photo) else {
            continue;
        };
        if groups.last().is_none_or(|last| last.number != face.group) {
            groups.push(FaceGroup {
                number: face.group,
                name: names.remove(&face.group),
                photos: 0,
                portrait: None,
            });
            best = 0.0;
            last_photo = None;
        }
        let Some(group) = groups.last_mut() else {
            continue;
        };
        if last_photo != Some(face.photo) {
            group.photos += 1;
            last_photo = Some(face.photo);
        }
        let quality = quality(&face, size);
        if group.portrait.is_none() || quality > best {
            best = quality;
            group.portrait = Some(Portrait::of(&face.photo, face.frame));
        }
    }
    groups.extend(names.into_iter().map(|(number, name)| FaceGroup {
        number,
        name: Some(name),
        photos: 0,
        portrait: None,
    }));
    groups.sort_by_key(|group| (std::cmp::Reverse(group.photos), group.number));
    Ok(groups)
}

/// How well a face shows who it is: seen clearly, and large enough.
fn quality(face: &GroupedFace, (width, height): (u32, u32)) -> f32 {
    let side = (face.frame.width * width as f32).min(face.frame.height * height as f32);
    face.score * side.min(SHARP_SIDE)
}

/// As the user meant it: without useless spaces. `None` if nothing is left. The
/// error is a message for the user.
pub fn clean_name(typed: &str) -> std::result::Result<Option<String>, String> {
    let name = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.chars().count() > MAX_NAME_LENGTH {
        return Err(format!(
            "Ce nom est trop long : {MAX_NAME_LENGTH} caractères au plus."
        ));
    }
    Ok((!name.is_empty()).then_some(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::Face;
    use crate::faces::tests::face;
    use crate::test_support::TestFolder;

    fn hash(name: &str) -> blake3::Hash {
        blake3::hash(name.as_bytes())
    }

    /// Photos of 1,000 by 500 pixels, with the group of each of their faces.
    fn library(photos: &[(&str, &[i64])]) -> (TestFolder, FaceStore) {
        let folder = TestFolder::new();
        let mut store = FaceStore::open(folder.path()).unwrap();
        let mut groups = Vec::new();
        for (photo, faces) in photos {
            let found: Vec<_> = faces.iter().map(|_| face(0.1)).collect();
            store.save(&hash(photo), &found).unwrap();
            groups.extend(*faces);
        }
        let known = store.version().unwrap();
        let (ids, _) = store.faces_to_group().unwrap();
        assert!(
            store
                .save_groups(ids.into_iter().zip(groups), &[], known)
                .unwrap()
        );
        (folder, store)
    }

    #[test]
    fn people_are_told_from_left_to_right() {
        let folder = TestFolder::new();
        let mut store = FaceStore::open(folder.path()).unwrap();
        // The third has no group yet.
        for (photo, lefts) in [("a", [0.5, 0.1, 0.3]), ("other", [0.2, 0.4, 0.6])] {
            store.save(&hash(photo), &lefts.map(face)).unwrap();
        }
        let version = store.version().unwrap();
        let groups = [(1, 7), (2, 8), (4, 9)].into_iter();
        assert!(store.save_groups(groups, &[], version).unwrap());
        store.rename(8, Some("Léa")).unwrap();

        let found: Vec<_> = people(&hash("a"), &store)
            .unwrap()
            .into_iter()
            .map(|person| (person.number, person.name, person.frames[0].left))
            .collect();
        assert_eq!(found, [(8, Some("Léa".to_owned()), 0.1), (7, None, 0.5)]);
    }

    fn sizes(photos: &[&str]) -> HashMap<blake3::Hash, (u32, u32)> {
        photos
            .iter()
            .map(|photo| (hash(photo), (1000, 500)))
            .collect()
    }

    /// Number, name and photos of each group.
    fn summary(photos: &[&str], store: &FaceStore) -> Vec<(i64, Option<String>, usize)> {
        groups(&sizes(photos), store)
            .unwrap()
            .into_iter()
            .map(|group| (group.number, group.name, group.photos))
            .collect()
    }

    #[test]
    fn the_largest_groups_come_first_and_absent_photos_do_not_count() {
        let (_folder, mut store) =
            library(&[("a", &[1, 2]), ("b", &[2, 3]), ("c", &[2]), ("gone", &[4])]);
        store.rename(3, Some("Léa")).unwrap();
        let expected = [(2, None, 3), (1, None, 1), (3, Some("Léa".to_owned()), 1)];
        assert_eq!(summary(&["a", "b", "c"], &store), expected);
    }

    #[test]
    fn a_name_is_shown_even_without_any_photo() {
        let (_folder, mut store) = library(&[("a", &[1])]);
        store.rename(1, Some("Léa")).unwrap();
        let groups = groups(&HashMap::new(), &store).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!((groups[0].photos, &groups[0].portrait), (0, &None));
    }

    #[test]
    fn someone_twice_in_a_photo_counts_once() {
        let (_folder, mut store) = library(&[("mirror", &[1, 2])]);
        store.rename(1, Some("Léa")).unwrap();
        store.join(2, 1).unwrap();
        let expected = [(1, Some("Léa".to_owned()), 1)];
        assert_eq!(summary(&["mirror"], &store), expected);
    }

    #[test]
    fn the_portrait_is_a_clear_face_and_not_the_first() {
        let folder = TestFolder::new();
        let mut store = FaceStore::open(folder.path()).unwrap();
        let sized = |side: f32, score| {
            let frame = Frame {
                left: 0.0,
                top: 0.0,
                width: side / 1000.0,
                height: side / 500.0,
            };
            Face {
                frame,
                score,
                ..face(0.0)
            }
        };
        for (name, side, score) in [
            ("small", 60.0, 0.95),
            ("unclear", 400.0, 0.7),
            ("good", 250.0, 0.9),
        ] {
            store.save(&hash(name), &[sized(side, score)]).unwrap();
        }
        let known = store.version().unwrap();
        let (ids, _) = store.faces_to_group().unwrap();
        store
            .save_groups(ids.into_iter().map(|id| (id, 1)), &[], known)
            .unwrap();
        let groups = groups(&sizes(&["small", "unclear", "good"]), &store).unwrap();
        let portrait = groups[0].portrait.as_ref().unwrap();
        assert_eq!(portrait.photo, hash("good").to_hex().as_str());
    }

    #[test]
    fn a_name_is_kept_without_its_useless_spaces() {
        assert_eq!(
            clean_name("  Mamie   Jeanne "),
            Ok(Some("Mamie Jeanne".into()))
        );
        assert_eq!(clean_name("  "), Ok(None));
        assert!(clean_name(&"é".repeat(100)).unwrap().is_some());
        assert!(clean_name(&"é".repeat(101)).is_err());
    }
}
