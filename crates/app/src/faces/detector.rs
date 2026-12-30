//! Finds faces with YuNet, a small model published by OpenCV (MIT licence).

use std::path::Path;

use image::{RgbImage, imageops};
use photo_core::face::{DetectedFace, Frame, keep_distinct};
use rten::{Model, NodeId};
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, Tensor};

use crate::models::{self, ModelError, ModelFile};

/// As its authors call it.
pub const NAME: &str = "YuNet";

/// github.com/opencv/opencv_zoo, folder models/face_detection_yunet.
const FILE: ModelFile = ModelFile {
    name: "face_detection_yunet_2026may.onnx",
    hash: "226e749f6dba5390a1b1415d8177c54d2d74328824b111cdc4a136416c6de365",
};

/// Longest side of the image given to the model. On real photos, 640 missed a
/// quarter of the faces, and 1920 found almost none more for twice the time.
const LONGEST_SIDE: u32 = 1280;

/// Below, what the model finds is often not a face.
const MIN_SCORE: f32 = 0.8;

/// The model looks at the image through three grids, whose cells have these
/// sides: the finest finds the small faces.
const CELL_SIDES: [usize; 3] = [8, 16, 32];

/// For each grid, in this order. Together, the first two make the score.
const OUTPUTS: [&str; 4] = ["cls", "obj", "bbox", "kps"];

pub struct Detector {
    model: Model,
    input: NodeId,
    /// Those of the first grid, then of the second...
    outputs: Vec<NodeId>,
}

impl Detector {
    pub fn load(folder: &Path) -> Result<Self, ModelError> {
        let model = models::load(folder, &FILE)?;
        let unusable = |reason: String| ModelError::Unusable {
            name: FILE.name,
            reason,
        };
        let input = *model
            .input_ids()
            .first()
            .ok_or_else(|| unusable("aucune entrée".to_owned()))?;
        let mut outputs = Vec::new();
        for side in CELL_SIDES {
            for name in OUTPUTS {
                let id = model.node_id(&format!("{name}_{side}"));
                outputs.push(id.map_err(|error| unusable(error.to_string()))?);
            }
        }
        Ok(Self {
            model,
            input,
            outputs,
        })
    }

    /// Faces of the photo, in its own pixels.
    pub fn detect(&self, photo: &RgbImage) -> Result<Vec<DetectedFace>, String> {
        let longest = photo.width().max(photo.height());
        let scale = (LONGEST_SIDE as f32 / longest as f32).min(1.0);
        let reduced = |side: u32| ((side as f32 * scale).round() as u32).max(1);
        let small = imageops::thumbnail(photo, reduced(photo.width()), reduced(photo.height()));

        // The grids must fall right: black is added on the right and below.
        let padded = |side: u32| side.next_multiple_of(32) as usize;
        let (width, height) = (padded(small.width()), padded(small.height()));
        let mut input = NdTensor::<f32, 4>::zeros([1, 3, height, width]);
        for (x, y, pixel) in small.enumerate_pixels() {
            // This model wants blue first.
            for (channel, value) in pixel.0.iter().rev().enumerate() {
                input[[0, channel, y as usize, x as usize]] = f32::from(*value);
            }
        }

        let answers = self
            .model
            .run(
                vec![(self.input, input.into())],
                &self.outputs,
                Some(models::on_one_core()),
            )
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|answer| {
                let answer: Tensor<f32> = answer
                    .try_into()
                    .map_err(|_| "réponse inattendue du modèle".to_owned())?;
                Ok(answer.to_vec())
            })
            .collect::<Result<Vec<_>, String>>()?;

        let mut faces = Vec::new();
        for (side, answers) in CELL_SIDES
            .into_iter()
            .zip(answers.as_chunks::<{ OUTPUTS.len() }>().0)
        {
            read_grid(answers, side, width / side, scale, &mut faces);
        }
        Ok(keep_distinct(faces))
    }
}

/// Translates what the model says about each cell of a grid, line by line.
/// Places are given from the corner of the cell, in cells.
fn read_grid(
    [class, object, frames, marks]: &[Vec<f32>; OUTPUTS.len()],
    cell_side: usize,
    columns: usize,
    scale: f32,
    faces: &mut Vec<DetectedFace>,
) {
    let unit = cell_side as f32 / scale;
    let cells = class.iter().zip(object).zip(
        frames
            .as_chunks::<4>()
            .0
            .iter()
            .zip(marks.as_chunks::<10>().0),
    );
    for (index, ((class, object), (frame, marks))) in cells.enumerate() {
        let score = (class.clamp(0.0, 1.0) * object.clamp(0.0, 1.0)).sqrt();
        // Tested apart: every comparison with "not a number" is false.
        if score.is_nan() || score < MIN_SCORE {
            continue;
        }
        let (column, line) = ((index % columns) as f32, (index / columns) as f32);
        let (width, height) = (frame[2].exp() * unit, frame[3].exp() * unit);
        faces.push(DetectedFace {
            frame: Frame {
                left: (column + frame[0]) * unit - width / 2.0,
                top: (line + frame[1]) * unit - height / 2.0,
                width,
                height,
            },
            marks: std::array::from_fn(|mark| {
                (
                    (column + marks[2 * mark]) * unit,
                    (line + marks[2 * mark + 1]) * unit,
                )
            }),
            score,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_is_translated_into_a_face_of_the_photo() {
        // Three columns and two lines. The only sure face is in the last cell of
        // the second line, that is column 2, line 1.
        let mut class = vec![0.1; 6];
        let mut object = vec![1.0; 6];
        class[5] = 0.81;
        // Out of range, as a model can answer.
        object[5] = 1.2;
        class[0] = f32::NAN;
        let mut frames = vec![0.0; 24];
        // Centre in the middle of the cell, twice as wide as it is high.
        frames[20..].copy_from_slice(&[0.5, 0.5, 4f32.ln(), 2f32.ln()]);
        let mut marks = vec![0.0; 60];
        marks[50..52].copy_from_slice(&[0.25, 0.75]);

        let mut faces = Vec::new();
        // The photo was reduced by two for the model.
        read_grid(&[class, object, frames, marks], 8, 3, 0.5, &mut faces);

        assert_eq!(faces.len(), 1);
        let face = &faces[0];
        assert!((face.score - 0.9).abs() < 1e-4);
        assert_eq!(face.marks[0], (36.0, 28.0));
        assert_eq!(face.marks[1], (32.0, 16.0));
        let Frame {
            left,
            top,
            width,
            height,
        } = face.frame;
        for (found, expected) in [(left, 8.0), (top, 8.0), (width, 64.0), (height, 32.0)] {
            assert!((found - expected).abs() < 1e-3, "{:?}", face.frame);
        }
    }
}
