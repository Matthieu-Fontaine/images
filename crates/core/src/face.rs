//! Geometry of the faces found in a photo, in pixels of the upright photo.

/// Faces smaller than this say too little about who they are.
pub const MIN_FACE_SIDE: f32 = 40.0;

/// Two frames that share more than this are the same face, found twice.
const MAX_OVERLAP: f32 = 0.3;

/// Side of the square image given to the recognition model.
pub const ALIGNED_SIDE: u32 = 112;

/// Where that model expects the marks of a face, in the order of [`Marks`].
/// These places are part of the model: it was trained with them.
const EXPECTED_MARKS: Marks = [
    (38.2946, 51.6963),
    (73.5318, 51.5014),
    (56.0252, 71.7366),
    (41.5493, 92.3655),
    (70.7299, 92.2041),
];

pub type Point = (f32, f32);

/// Both eyes, the tip of the nose, both corners of the mouth. Of two, the first
/// is the one on the left of the image.
pub type Marks = [Point; 5];

/// Frame around a face. It may go past the edges of the photo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Frame {
    /// Share of the two frames that they have in common, from 0 to 1.
    fn overlap(&self, other: &Self) -> f32 {
        let common = |start: f32, length: f32, other_start: f32, other_length: f32| {
            ((start + length).min(other_start + other_length) - start.max(other_start)).max(0.0)
        };
        let shared = common(self.left, self.width, other.left, other.width)
            * common(self.top, self.height, other.top, other.height);
        shared / (self.width * self.height + other.width * other.height - shared)
    }

    /// The part inside the photo, as shares of its sides. It stays right whatever
    /// the size at which the photo is shown.
    pub fn relative_to(&self, width: u32, height: u32) -> Self {
        let share = |start: f32, length: f32, side: u32| {
            let side = side as f32;
            let from = (start / side).clamp(0.0, 1.0);
            let to = ((start + length) / side).clamp(0.0, 1.0);
            (from, to - from)
        };
        let (left, width) = share(self.left, self.width, width);
        let (top, height) = share(self.top, self.height, height);
        Self {
            left,
            top,
            width,
            height,
        }
    }
}

/// Room left around a face to recognise someone: hair, chin, a bit of neck.
const PORTRAIT_MARGIN: f32 = 1.6;

/// A square part of a photo, in whole pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Square {
    pub left: u32,
    pub top: u32,
    pub side: u32,
}

/// Where to cut a photo of this size to show the face of this frame, given in
/// shares of its sides. At an edge, the square moves rather than leave the photo.
/// `None` if the photo is empty.
pub fn portrait(frame: &Frame, width: u32, height: u32) -> Option<Square> {
    let shortest = width.min(height);
    if shortest == 0 {
        return None;
    }
    let (across, down) = (width as f32, height as f32);
    let face = (frame.width * across).max(frame.height * down);
    // Conversions from decimals stop at 0 and at the largest whole number.
    let side = ((face * PORTRAIT_MARGIN).round() as u32).clamp(1, shortest);
    let start =
        |middle: f32, length: u32| ((middle - side as f32 / 2.0).round() as u32).min(length - side);
    Some(Square {
        left: start((frame.left + frame.width / 2.0) * across, width),
        top: start((frame.top + frame.height / 2.0) * down, height),
        side,
    })
}

/// A place where the detection model sees a face.
#[derive(Debug, Clone, PartialEq)]
pub struct DetectedFace {
    pub frame: Frame,
    pub marks: Marks,
    /// How sure the model is, from 0 to 1.
    pub score: f32,
}

/// The model finds each face several times: keeps the best of each, then leaves
/// out those that are too small.
pub fn keep_distinct(mut faces: Vec<DetectedFace>) -> Vec<DetectedFace> {
    faces.sort_by(|left, right| right.score.total_cmp(&left.score));
    let mut kept: Vec<DetectedFace> = Vec::new();
    for face in faces {
        if kept
            .iter()
            .all(|better| better.frame.overlap(&face.frame) <= MAX_OVERLAP)
        {
            kept.push(face);
        }
    }
    kept.retain(|face| face.frame.width.min(face.frame.height) >= MIN_FACE_SIDE);
    kept
}

/// Turns, scales and shifts the photo so that a face stands where the model
/// expects it. Nothing else: a face must not be distorted.
#[derive(Debug, Clone, Copy)]
pub struct Alignment {
    /// Together, the rotation and the scale.
    along: f32,
    across: f32,
    /// Centres of the marks, in the photo and in the aligned image.
    from: Point,
    to: Point,
}

impl Alignment {
    /// The best such movement, in the sense of least squares: five marks never
    /// all fit. `None` if they are in the same place, which gives no direction.
    pub fn of(marks: &Marks) -> Option<Self> {
        let (from, to) = (centre(marks), centre(&EXPECTED_MARKS));
        let (mut along, mut across, mut spread) = (0.0, 0.0, 0.0);
        for (mark, expected) in marks.iter().zip(&EXPECTED_MARKS) {
            let (x, y) = (mark.0 - from.0, mark.1 - from.1);
            let (u, v) = (expected.0 - to.0, expected.1 - to.1);
            along += x * u + y * v;
            across += x * v - y * u;
            spread += x * x + y * y;
        }
        let alignment = Self {
            along: along / spread,
            across: across / spread,
            from,
            to,
        };
        let scale = alignment.scale();
        (scale.is_finite() && scale > 0.0).then_some(alignment)
    }

    /// Pixels of the aligned image for one pixel of the photo.
    pub fn scale(&self) -> f32 {
        self.along.hypot(self.across)
    }

    /// Point of the photo shown at this point of the aligned image.
    pub fn source_of(&self, (x, y): Point) -> Point {
        let (u, v) = (x - self.to.0, y - self.to.1);
        let square = self.along * self.along + self.across * self.across;
        (
            (self.along * u + self.across * v) / square + self.from.0,
            (self.along * v - self.across * u) / square + self.from.1,
        )
    }
}

fn centre(marks: &Marks) -> Point {
    let count = marks.len() as f32;
    let sum = marks
        .iter()
        .fold((0.0, 0.0), |sum, mark| (sum.0 + mark.0, sum.1 + mark.1));
    (sum.0 / count, sum.1 / count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(left: f32, side: f32, score: f32) -> DetectedFace {
        DetectedFace {
            frame: Frame {
                left,
                top: 0.0,
                width: side,
                height: side,
            },
            marks: EXPECTED_MARKS,
            score,
        }
    }

    #[test]
    fn a_face_found_twice_is_kept_once() {
        let kept = keep_distinct(vec![
            face(5.0, 100.0, 0.8),
            face(0.0, 100.0, 0.9),
            face(90.0, 100.0, 0.85),
        ]);
        let scores: Vec<_> = kept.iter().map(|face| face.score).collect();
        assert_eq!(scores, [0.9, 0.85]);
    }

    #[test]
    fn small_faces_are_left_out() {
        let kept = keep_distinct(vec![face(0.0, 39.0, 0.99), face(200.0, 40.0, 0.8)]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].frame.width, 40.0);
    }

    #[test]
    fn a_frame_is_cut_at_the_edges_of_the_photo() {
        let frame = Frame {
            left: -10.0,
            top: 50.0,
            width: 60.0,
            height: 100.0,
        };
        let expected = Frame {
            left: 0.0,
            top: 0.5,
            width: 0.25,
            height: 0.5,
        };
        assert_eq!(frame.relative_to(200, 100), expected);
    }

    #[test]
    fn a_portrait_is_a_square_around_the_face() {
        let frame = |left, top, width, height| Frame {
            left,
            top,
            width,
            height,
        };
        let square = |left, top, side| Some(Square { left, top, side });
        // 100 by 80 pixels, centred on (500, 300).
        let middle = frame(0.45, 0.52, 0.1, 0.16);
        assert_eq!(portrait(&middle, 1000, 500), square(420, 220, 160));
        // Against the edges, it is as large but no longer centred.
        let corner = frame(0.0, 0.0, 0.1, 0.16);
        assert_eq!(portrait(&corner, 1000, 500), square(0, 0, 160));
        let other_corner = frame(0.9, 0.84, 0.1, 0.16);
        assert_eq!(portrait(&other_corner, 1000, 500), square(840, 340, 160));
        // A face that fills the photo.
        let whole = frame(0.0, 0.0, 1.0, 1.0);
        assert_eq!(portrait(&whole, 1000, 500), square(250, 0, 500));
        assert_eq!(portrait(&whole, 0, 500), None);
        // The page could send anything.
        let absurd = frame(f32::NAN, -5.0, f32::INFINITY, 2.0);
        assert_eq!(portrait(&absurd, 1000, 500), square(0, 0, 500));
        assert_eq!(portrait(&frame(0.5, 0.5, 0.0, 0.0), 9, 9).unwrap().side, 1);
    }

    #[test]
    fn alignment_finds_a_face_that_is_turned_scaled_and_shifted() {
        // Three times larger, a quarter turn, then moved.
        let place = |(x, y): Point| (-3.0 * y + 900.0, 3.0 * x + 400.0);
        let alignment = Alignment::of(&EXPECTED_MARKS.map(place)).unwrap();

        assert!((alignment.scale() - 1.0 / 3.0).abs() < 1e-4);
        for point in [(0.0, 0.0), (56.0, 72.0), (111.0, 30.0)] {
            let (found, expected) = (alignment.source_of(point), place(point));
            assert!((found.0 - expected.0).abs() < 0.01, "{found:?}");
            assert!((found.1 - expected.1).abs() < 0.01, "{found:?}");
        }
    }

    #[test]
    fn marks_in_one_place_cannot_be_aligned() {
        assert!(Alignment::of(&[(10.0, 10.0); 5]).is_none());
        assert!(Alignment::of(&[(f32::NAN, 10.0); 5]).is_none());
    }
}
