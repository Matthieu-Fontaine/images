//! Finds the faces in photos and computes what tells people apart. Photos are
//! only read; the results are kept in a file of the application.

mod analysis;
mod background;
mod detector;
mod groups;
mod recogniser;
mod store;

use std::path::Path;

use image::RgbImage;
use photo_core::face::Frame;

use crate::models::{self, ModelError};
use detector::Detector;
use recogniser::Recogniser;

pub use analysis::{FaceCounts, counts};
pub use background::{AnalysisStatus, FaceAnalyser};
pub use detector::NAME as DETECTOR;
pub use groups::{Area, FaceGroup, Person, clean_name, groups, people};
pub use recogniser::NAME as RECOGNISER;
pub use store::{Correction, FaceStore, FaceStoreError};

/// A face, and the numbers that describe it: close for two photos of the same
/// person, far for two people.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    /// In shares of the sides of the photo.
    pub frame: Frame,
    /// How sure the detection is, from 0 to 1.
    pub score: f32,
    /// Of length 1, so that comparing two of them is a sum of products.
    pub description: Vec<f32>,
}

/// Finds and describes faces, in several photos at once. A trait so that tests
/// need no model.
pub trait FaceFinder: Sync {
    /// The error only concerns this photo.
    fn find(&self, photo: &RgbImage) -> Result<Vec<Face>, String>;
}

/// Loads what an analysis needs. Called by each one: the models take hundreds
/// of megabytes of memory, which are given back at the end.
pub type LoadFinder = fn() -> Result<Box<dyn FaceFinder>, ModelError>;

pub fn load_finder() -> Result<Box<dyn FaceFinder>, ModelError> {
    let folder = Path::new(models::FOLDER);
    Ok(Box::new(ModelFinder {
        detector: Detector::load(folder)?,
        recogniser: Recogniser::load(folder)?,
    }))
}

struct ModelFinder {
    detector: Detector,
    recogniser: Recogniser,
}

impl FaceFinder for ModelFinder {
    fn find(&self, photo: &RgbImage) -> Result<Vec<Face>, String> {
        let mut faces = Vec::new();
        for face in self.detector.detect(photo)? {
            // A face without a direction cannot be recognised.
            if let Some(description) = self.recogniser.describe(photo, &face.marks)? {
                faces.push(Face {
                    frame: face.frame.relative_to(photo.width(), photo.height()),
                    score: face.score,
                    description,
                });
            }
        }
        Ok(faces)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn face(left: f32) -> Face {
        Face {
            frame: Frame {
                left,
                top: 0.25,
                width: 0.2,
                height: 0.5,
            },
            score: 0.9,
            description: vec![0.6, 0.8],
        }
    }

    /// Finds one face for each 100 pixels of width.
    pub struct FakeFinder;

    impl FakeFinder {
        /// Widths of photos that cause trouble.
        pub const REFUSED: u32 = 13;
        pub const CRASHES: u32 = 17;
    }

    impl FaceFinder for FakeFinder {
        fn find(&self, photo: &RgbImage) -> Result<Vec<Face>, String> {
            match photo.width() {
                Self::REFUSED => Err("refused".to_owned()),
                Self::CRASHES => panic!("a bug in the model"),
                width => Ok((0..width / 100).map(|_| face(0.1)).collect()),
            }
        }
    }

    /// The models themselves are judged on real photos, by the owner: no face
    /// belongs in this repository.
    #[test]
    #[ignore = "needs the models: cargo test -- --ignored"]
    fn the_real_models_run() {
        // Tests start in the folder of the crate.
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(models::FOLDER);
        let finder = ModelFinder {
            detector: Detector::load(&folder).unwrap(),
            recogniser: Recogniser::load(&folder).unwrap(),
        };
        let photo = RgbImage::from_fn(700, 500, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])
        });
        assert_eq!(finder.find(&photo).unwrap(), []);

        let marks = [
            (300.0, 200.0),
            (400.0, 200.0),
            (350.0, 260.0),
            (310.0, 320.0),
            (390.0, 320.0),
        ];
        let description = finder.recogniser.describe(&photo, &marks).unwrap().unwrap();
        assert_eq!(description.len(), 512);
        let length: f32 = description.iter().map(|value| value * value).sum();
        assert!((length - 1.0).abs() < 1e-3);
    }
}
