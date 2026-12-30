//! Puts together the faces that look like the same person.
//!
//! Two groups are as close as their faces are on average. The two closest are
//! joined, again and again, until none are close enough: a single misleading
//! resemblance is then not enough to mix two people.

use std::collections::{HashMap, HashSet};

/// How close two groups must be, from -1 to 1. Chosen by the owner on real
/// photos: 0.25 joined more photos of one person, but mixed people too.
pub const MIN_SIMILARITY: f32 = 0.32;

/// Names a photo: the hash of its content.
pub type PhotoKey = [u8; 32];

#[derive(Debug, Clone)]
pub struct FaceToGroup {
    pub photo: PhotoKey,
    /// Group given by an earlier call. `None` for a new face.
    pub group: Option<i64>,
    /// Groups of other people, by the word of the user.
    pub refused: Vec<i64>,
    /// Of length 1, and as long for every face.
    pub description: Vec<f32>,
}

/// What is known of the groups besides their faces.
#[derive(Debug, Clone, Default)]
pub struct KnownGroups {
    pub named: HashSet<i64>,
    /// New groups get larger numbers. Some numbers may have no face any more, and
    /// still mean something.
    pub last_number: i64,
}

/// Gives the group of each face, in the same order. A face like no other is
/// alone in its group.
///
/// - Two faces of the same photo are never joined: they are two people.
/// - Faces already grouped stay together and keep their number. A new face can
///   join their group, or show that two of them are one. The number that stays
///   is the one with a name, or else the older.
/// - Two groups that have a name are never joined: only the user can say that two
///   names are one person.
/// - A face never joins a group it was refused, even through another.
///
/// Returns `None` as soon as `interrupted` says so.
pub fn group_faces(
    faces: &[FaceToGroup],
    known: &KnownGroups,
    interrupted: &dyn Fn() -> bool,
) -> Option<Vec<i64>> {
    let mut groups = Groups::new(faces, &known.named);
    // Earlier groups are already apart from one another, so only those with a
    // new face can be joined to something.
    let mut waiting = groups.with_new_faces.clone();
    while let Some(start) = waiting.pop() {
        if groups.all[start].is_none() || groups.is_settled(start) {
            continue;
        }
        // From each group to its closest, until two are the closest of each
        // other. Joining them at once gives the same result as always looking
        // for the closest two of all, without comparing everything each time:
        // no later union can come closer to a group than its parts were.
        let mut path = vec![start];
        while let Some(&last) = path.last() {
            if interrupted() {
                return None;
            }
            let previous = path.len().checked_sub(2).map(|index| path[index]);
            match groups.closest(last, previous) {
                // Nothing will ever be close to it, for the same reason.
                None => {
                    groups.settle(last);
                    path.pop();
                }
                Some(closest) if Some(closest) == previous => {
                    path.truncate(path.len() - 2);
                    waiting.push(groups.join(closest, last));
                }
                Some(closest) => path.push(closest),
            }
        }
    }
    Some(groups.numbers(faces.len(), known.last_number))
}

struct Group {
    /// `None` for a group that has only new faces.
    number: Option<i64>,
    has_name: bool,
    /// Every number its parts had, and every group they were refused.
    numbers: Vec<i64>,
    refused: Vec<i64>,
    /// Places in the list of faces.
    faces: Vec<usize>,
    /// Sorted.
    photos: Vec<PhotoKey>,
    /// Sum of the descriptions. The average similarity between the faces of two
    /// groups is the product of their sums, divided by both numbers of faces:
    /// there is no need to keep the similarity of each pair.
    sum: Vec<f32>,
}

impl Group {
    fn similarity(&self, other: &Self) -> f32 {
        product(&self.sum, &other.sum) / (self.faces.len() * other.faces.len()) as f32
    }

    /// Whatever it answers, joining two groups never makes the result closer to a
    /// third than both were, which the search relies on.
    fn may_join(&self, other: &Self) -> bool {
        let two_names = self.has_name && other.has_name;
        !two_names
            && !self.refuses(other)
            && !other.refuses(self)
            && !self.shares_a_photo_with(other)
    }

    fn refuses(&self, other: &Self) -> bool {
        self.refused
            .iter()
            .any(|number| other.numbers.contains(number))
    }

    fn shares_a_photo_with(&self, other: &Self) -> bool {
        let (few, many) = if self.photos.len() < other.photos.len() {
            (&self.photos, &other.photos)
        } else {
            (&other.photos, &self.photos)
        };
        few.iter().any(|photo| many.binary_search(photo).is_ok())
    }

    fn absorb(&mut self, other: &Self) {
        self.numbers.extend(&other.numbers);
        self.refused.extend(&other.refused);
        self.add(&other.faces, &other.photos, &other.sum);
    }

    fn add(&mut self, faces: &[usize], photos: &[PhotoKey], sum: &[f32]) {
        self.faces.extend(faces);
        self.photos.extend(photos);
        self.photos.sort_unstable();
        for (total, value) in self.sum.iter_mut().zip(sum) {
            *total += value;
        }
    }
}

struct Groups {
    /// `None` once joined to another. A group never changes place.
    all: Vec<Option<Group>>,
    /// Those that can still be joined to something.
    active: Vec<usize>,
    with_new_faces: Vec<usize>,
}

impl Groups {
    fn new(faces: &[FaceToGroup], named: &HashSet<i64>) -> Self {
        let mut all: Vec<Option<Group>> = Vec::new();
        let mut places = HashMap::new();
        let mut with_new_faces = Vec::new();
        for (index, face) in faces.iter().enumerate() {
            let place = match face.group {
                Some(number) => *places.entry(number).or_insert(all.len()),
                None => {
                    with_new_faces.push(all.len());
                    all.len()
                }
            };
            if place == all.len() {
                all.push(Some(Group {
                    number: face.group,
                    has_name: face.group.is_some_and(|number| named.contains(&number)),
                    numbers: face.group.into_iter().collect(),
                    refused: Vec::new(),
                    faces: Vec::new(),
                    photos: Vec::new(),
                    sum: vec![0.0; face.description.len()],
                }));
            }
            if let Some(group) = &mut all[place] {
                group.add(&[index], &[face.photo], &face.description);
                group.refused.extend(&face.refused);
            }
        }
        // The first face is the first treated.
        with_new_faces.reverse();
        Self {
            active: (0..all.len()).collect(),
            all,
            with_new_faces,
        }
    }

    /// The closest group that may be joined to this one. Of two equally close,
    /// `preferred` wins, or the search could turn in circles.
    fn closest(&self, place: usize, preferred: Option<usize>) -> Option<usize> {
        let group = self.all[place].as_ref()?;
        let mut best = None;
        let mut best_similarity = MIN_SIMILARITY;
        for &other in preferred.iter().chain(&self.active) {
            let Some(candidate) = &self.all[other] else {
                continue;
            };
            if other == place {
                continue;
            }
            let similarity = group.similarity(candidate);
            let is_better =
                similarity > best_similarity || (best.is_none() && similarity == best_similarity);
            // Tested last, because it takes longer.
            if is_better && group.may_join(candidate) {
                best = Some(other);
                best_similarity = similarity;
            }
        }
        best
    }

    /// Joins two groups and returns the place of the result.
    fn join(&mut self, one: usize, other: usize) -> usize {
        // A name stays, or else the oldest number; new groups have none.
        let rank = |place: usize| {
            let group = self.all[place].as_ref();
            let number = group.and_then(|group| group.number);
            let has_name = group.is_some_and(|group| group.has_name);
            (!has_name, number.is_none(), number, place)
        };
        let (kept, joined) = if rank(one) < rank(other) {
            (one, other)
        } else {
            (other, one)
        };
        if let Some(group) = self.all[joined].take()
            && let Some(kept) = &mut self.all[kept]
        {
            kept.absorb(&group);
        }
        self.settle(joined);
        kept
    }

    fn settle(&mut self, place: usize) {
        self.active.retain(|&active| active != place);
    }

    fn is_settled(&self, place: usize) -> bool {
        !self.active.contains(&place)
    }

    /// Number of the group of each face. New groups come after the others, in
    /// the order of their first face.
    fn numbers(self, faces: usize, last_number: i64) -> Vec<i64> {
        let mut groups: Vec<Group> = self.all.into_iter().flatten().collect();
        groups.sort_by_key(|group| group.faces.iter().min().copied());
        let known = groups.iter().filter_map(|group| group.number).max();
        let mut last = known.map_or(last_number, |number| number.max(last_number));
        let mut numbers = vec![0; faces];
        for group in groups {
            let number = group.number.unwrap_or_else(|| {
                last += 1;
                last
            });
            for face in group.faces {
                numbers[face] = number;
            }
        }
        numbers
    }
}

/// Sum of the products, term by term. In lanes, which the compiler turns into
/// instructions that work on several numbers at once: nearly all the time of a
/// grouping is spent here.
fn product(left: &[f32], right: &[f32]) -> f32 {
    let (left_lanes, left_rest) = left.as_chunks::<16>();
    let (right_lanes, right_rest) = right.as_chunks::<16>();
    let mut sums = [0.0; 16];
    for (left, right) in left_lanes.iter().zip(right_lanes) {
        for ((sum, left), right) in sums.iter_mut().zip(left).zip(right) {
            *sum += left * right;
        }
    }
    let rest: f32 = left_rest.iter().zip(right_rest).map(|(l, r)| l * r).sum();
    sums.iter().sum::<f32>() + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A face in this direction, in degrees: 71 degrees apart is close enough,
    /// 72 is not.
    fn face(photo: u8, degrees: f32) -> FaceToGroup {
        let (sine, cosine) = degrees.to_radians().sin_cos();
        FaceToGroup {
            photo: [photo; 32],
            group: None,
            refused: Vec::new(),
            description: vec![cosine, sine],
        }
    }

    fn known(photo: u8, degrees: f32, group: i64) -> FaceToGroup {
        FaceToGroup {
            group: Some(group),
            ..face(photo, degrees)
        }
    }

    fn group(faces: &[FaceToGroup]) -> Vec<i64> {
        group_with_names(faces, &[])
    }

    fn group_with_names(faces: &[FaceToGroup], named: &[i64]) -> Vec<i64> {
        let known = KnownGroups {
            named: named.iter().copied().collect(),
            last_number: 0,
        };
        group_faces(faces, &known, &|| false).unwrap()
    }

    #[test]
    fn close_faces_are_joined_and_others_left_alone() {
        assert_eq!(group(&[]), []);
        let faces = [face(1, 0.0), face(2, 100.0), face(3, 10.0), face(4, 200.0)];
        assert_eq!(group(&faces), [1, 2, 1, 3]);
        assert_eq!(group(&[face(1, 0.0), face(2, 71.0)]), [1, 1]);
        assert_eq!(group(&[face(1, 0.0), face(2, 72.0)]), [1, 2]);
    }

    #[test]
    fn faces_of_one_photo_are_never_joined_even_through_another() {
        // Twins on photo 1, and one of them again on photo 2.
        let faces = [face(1, 0.0), face(1, 4.0), face(2, 3.0)];
        assert_eq!(group(&faces), [1, 2, 2]);
        // Identical faces, as in a collage.
        assert_eq!(group(&[face(1, 0.0), face(1, 0.0)]), [1, 2]);
    }

    #[test]
    fn a_group_is_judged_as_a_whole() {
        // The last one is close to the second, but not to both on average.
        let faces = [face(1, 0.0), face(2, 30.0), face(3, 95.0)];
        assert_eq!(group(&faces), [1, 1, 2]);
    }

    #[test]
    fn earlier_groups_keep_their_number_and_their_faces() {
        // Group 7 would not be made today: its faces are far apart.
        let faces = [
            known(1, 0.0, 7),
            known(2, 90.0, 7),
            known(3, 200.0, 4),
            face(4, 205.0),
            face(5, 300.0),
        ];
        assert_eq!(group(&faces), [7, 7, 4, 4, 8]);
    }

    #[test]
    fn a_new_face_can_show_that_two_groups_are_one() {
        // 73 degrees apart: too far alone, close enough with one in the middle.
        let two = [known(1, 73.0, 9), known(2, 0.0, 3)];
        assert_eq!(group(&two), [9, 3]);
        let [one, other] = two;
        assert_eq!(group(&[one, other, face(3, 30.0)]), [3, 3, 3]);
    }

    #[test]
    fn two_names_are_never_joined() {
        let faces = [known(1, 0.0, 3), known(2, 10.0, 9), face(3, 6.0)];
        assert_eq!(group(&faces), [3, 3, 3]);
        // The new face goes to the closest of the two.
        assert_eq!(group_with_names(&faces, &[3, 9]), [3, 9, 9]);
        // One name wins over an older number.
        assert_eq!(group_with_names(&faces, &[9]), [9, 9, 9]);
    }

    #[test]
    fn a_number_without_any_face_is_not_given_again() {
        let known = KnownGroups {
            last_number: 4,
            ..KnownGroups::default()
        };
        let numbers = group_faces(&[face(1, 0.0)], &known, &|| false);
        assert_eq!(numbers.unwrap(), [5]);
    }

    #[test]
    fn a_face_never_joins_a_group_it_was_refused() {
        let refusing = FaceToGroup {
            refused: vec![1],
            ..known(3, 1.0, 5)
        };
        let faces = [known(1, 0.0, 1), known(2, 40.0, 2), refusing];
        // The new face joins 1, 2 and 5, one after the other.
        let new = face(4, 10.0);
        let numbers = group(&[&faces[..], &[new]].concat());
        assert_ne!(numbers[0], numbers[2]);
        // Even through a group that is close to both.
        assert_eq!(numbers.iter().collect::<HashSet<_>>().len(), 2);
    }

    #[test]
    fn stops_when_asked() {
        let faces = [face(1, 0.0), face(2, 10.0)];
        assert_eq!(group_faces(&faces, &KnownGroups::default(), &|| true), None);
    }

    /// The plain method, too slow for a real library: looks at every pair of
    /// groups before each union.
    fn plain_grouping(faces: &[FaceToGroup], known: &KnownGroups) -> Vec<i64> {
        let mut groups = Groups::new(faces, &known.named);
        loop {
            let mut best: Option<(f32, usize, usize)> = None;
            for one in 0..faces.len() {
                for other in 0..one {
                    let (Some(left), Some(right)) = (&groups.all[one], &groups.all[other]) else {
                        continue;
                    };
                    let similarity = left.similarity(right);
                    if similarity >= best.map_or(MIN_SIMILARITY, |(best, ..)| best)
                        && left.may_join(right)
                    {
                        best = Some((similarity, one, other));
                    }
                }
            }
            match best {
                Some((_, one, other)) => groups.join(one, other),
                None => return groups.numbers(faces.len(), known.last_number),
            };
        }
    }

    #[test]
    fn gives_the_same_groups_as_the_plain_method() {
        // Always the same invented numbers (xorshift), so that a failure can be
        // studied.
        let mut state = 0x2545_F491_4F6C_DD1D_u64;
        let mut random = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 40) as f32 / (1u64 << 24) as f32 - 0.5
        };
        let (mut joined, mut kept_apart) = (0, 0);
        let nothing = KnownGroups::default();
        for _ in 0..40 {
            // Eight people, seen with more or less noise, two or so per photo.
            let people: Vec<Vec<f32>> = (0..8)
                .map(|_| (0..20).map(|_| random()).collect())
                .collect();
            let faces: Vec<_> = (0..60)
                .map(|index| {
                    let person = &people[((random() + 0.5) * 8.0) as usize % 8];
                    let mut description: Vec<f32> =
                        person.iter().map(|value| value + random() * 1.4).collect();
                    let length = product(&description, &description).sqrt();
                    description.iter_mut().for_each(|value| *value /= length);
                    FaceToGroup {
                        photo: [(index / 2) as u8; 32],
                        group: None,
                        refused: Vec::new(),
                        description,
                    }
                })
                .collect();
            let numbers = group(&faces);
            assert_eq!(numbers, plain_grouping(&faces, &nothing));
            joined += faces.len() - *numbers.iter().max().unwrap() as usize;

            // Six faces are already known, one per group, and four have a name.
            // Two faces were taken out of one of them.
            let mut faces = faces;
            for (index, number) in (1..=6).enumerate() {
                faces[index * 7].group = Some(number);
            }
            faces[20].refused = vec![1, 6];
            faces[21].refused = vec![5];
            let known = KnownGroups {
                named: HashSet::from([1, 2, 3, 4]),
                last_number: 6,
            };
            let numbers = group_faces(&faces, &known, &|| false).unwrap();
            assert_eq!(numbers, plain_grouping(&faces, &known));
            kept_apart += usize::from(numbers != plain_grouping(&faces, &nothing));
        }
        // Otherwise the comparison would prove nothing.
        assert!(joined > 500, "{joined}");
        assert!(kept_apart > 10, "{kept_apart}");
    }
}
