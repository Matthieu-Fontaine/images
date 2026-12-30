//! Describes a face with AuraFace, published by fal (Apache 2.0 licence).

use std::path::Path;

use image::{Rgb, RgbImage};
use photo_core::face::{ALIGNED_SIDE, Alignment, Marks, Point};
use rten::Model;
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, Tensor};

use crate::models::{self, ModelError, ModelFile};

/// As its authors call it.
pub const NAME: &str = "AuraFace";

/// huggingface.co/fal/AuraFace-v1. InsightFace has a model under the same name,
/// closed to commercial use: the hash tells them apart.
const FILE: ModelFile = ModelFile {
    name: "glintr100.onnx",
    hash: "6e0e149eed58099079694358a72f9ae56b1e7dc864198c3ab34fe2fda50cfcb7",
};

/// A large face is reduced by averaging up to this number of points, squared,
/// for each pixel. Taking a single one would add noise.
const MAX_SAMPLES: f32 = 8.0;

pub struct Recogniser {
    model: Model,
}

impl Recogniser {
    pub fn load(folder: &Path) -> Result<Self, ModelError> {
        let model = models::load(folder, &FILE)?;
        Ok(Self { model })
    }

    /// `None` if the marks do not make a face.
    pub fn describe(&self, photo: &RgbImage, marks: &Marks) -> Result<Option<Vec<f32>>, String> {
        let Some(alignment) = Alignment::of(marks) else {
            return Ok(None);
        };
        let face = aligned(photo, &alignment);
        let side = ALIGNED_SIDE as usize;
        let mut input = NdTensor::<f32, 4>::zeros([1, 3, side, side]);
        for (x, y, pixel) in face.enumerate_pixels() {
            for (channel, value) in pixel.0.iter().enumerate() {
                // From -1 to 1, as during its training.
                input[[0, channel, y as usize, x as usize]] = f32::from(*value) / 127.5 - 1.0;
            }
        }
        let answer: Tensor<f32> = self
            .model
            .run_one(input.into(), Some(models::on_one_core()))
            .map_err(|error| error.to_string())?
            .try_into()
            .map_err(|_| "réponse inattendue du modèle".to_owned())?;
        Ok(unit_length(answer.to_vec()))
    }
}

fn unit_length(mut values: Vec<f32>) -> Option<Vec<f32>> {
    let length = values.iter().map(|value| value * value).sum::<f32>().sqrt();
    if !length.is_finite() || length == 0.0 {
        return None;
    }
    for value in &mut values {
        *value /= length;
    }
    Some(values)
}

/// The face, upright and at the size the model expects.
fn aligned(photo: &RgbImage, alignment: &Alignment) -> RgbImage {
    let samples = (1.0 / alignment.scale()).ceil().clamp(1.0, MAX_SAMPLES) as u32;
    // Points spread evenly inside a pixel, whose centre is its coordinate.
    let inside = |index: u32| (index as f32 + 0.5) / samples as f32 - 0.5;
    RgbImage::from_fn(ALIGNED_SIDE, ALIGNED_SIDE, |x, y| {
        let mut sum = [0.0; 3];
        for (row, column) in
            (0..samples).flat_map(|row| (0..samples).map(move |column| (row, column)))
        {
            let point = (x as f32 + inside(column), y as f32 + inside(row));
            let colour = colour_at(photo, alignment.source_of(point));
            for (sum, value) in sum.iter_mut().zip(colour) {
                *sum += value;
            }
        }
        Rgb(sum.map(|value| (value / (samples * samples) as f32).round() as u8))
    })
}

/// Mix of the four pixels around this point. Black outside the photo.
fn colour_at(photo: &RgbImage, (x, y): Point) -> [f32; 3] {
    let (left, top) = (x.floor(), y.floor());
    let (right_share, bottom_share) = (x - left, y - top);
    let mut mix = [0.0; 3];
    for (column, row, share) in [
        (left, top, (1.0 - right_share) * (1.0 - bottom_share)),
        (left + 1.0, top, right_share * (1.0 - bottom_share)),
        (left, top + 1.0, (1.0 - right_share) * bottom_share),
        (left + 1.0, top + 1.0, right_share * bottom_share),
    ] {
        // Tested first: converting a negative number would give 0.
        if column < 0.0 || row < 0.0 {
            continue;
        }
        if let Some(pixel) = photo.get_pixel_checked(column as u32, row as u32) {
            for (mix, value) in mix.iter_mut().zip(pixel.0) {
                *mix += share * f32::from(value);
            }
        }
    }
    mix
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_mixed_from_its_neighbours_and_black_outside() {
        let photo = RgbImage::from_fn(2, 1, |x, _| Rgb([if x == 0 { 100 } else { 200 }, 0, 0]));
        assert_eq!(colour_at(&photo, (0.0, 0.0))[0], 100.0);
        assert_eq!(colour_at(&photo, (0.25, 0.0))[0], 125.0);
        assert_eq!(colour_at(&photo, (0.0, 0.5))[0], 50.0);
        assert_eq!(colour_at(&photo, (-5.0, 0.0))[0], 0.0);
        assert_eq!(colour_at(&photo, (5.0, 0.0))[0], 0.0);
    }

    #[test]
    fn a_description_has_a_length_of_one() {
        assert_eq!(unit_length(vec![3.0, 4.0]), Some(vec![0.6, 0.8]));
        assert_eq!(unit_length(vec![0.0, 0.0]), None);
        assert_eq!(unit_length(vec![f32::NAN, 1.0]), None);
    }
}
