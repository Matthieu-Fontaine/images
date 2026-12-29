//! Turns the bytes of a photo into what the gallery needs. Never touches a file.

mod jpeg;
mod position;

use std::io::Cursor;
use std::panic::{self, AssertUnwindSafe};

use exif::{In, Tag, Value};
use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{
    DynamicImage, ImageDecoder, ImageEncoder, ImageError, ImageFormat, ImageReader, Rgb, RgbImage,
    imageops,
};
use photo_core::capture_date::CaptureDate;
use photo_core::face::{self, Frame};

pub use position::position;

/// Longest side of a thumbnail. An ordinary 3:2 photo keeps 320 pixels on its
/// short side, enough for a square tile on a high-density screen.
const THUMBNAIL_SIDE: u32 = 480;
const THUMBNAIL_QUALITY: u8 = 80;

/// Side of the picture of a face, twice as sharp as the circle that shows it.
const PORTRAIT_SIDE: u32 = 240;

/// Refuses images that would need more memory than this once decoded. It allows
/// about 180 megapixels and protects small machines from corrupt headers.
const MAX_DECODED_BYTES: u64 = 512 * 1024 * 1024;

/// Colour profiles are normally a few kilobytes; larger ones are not worth
/// copying into every thumbnail.
const MAX_ICC_PROFILE_BYTES: usize = 16 * 1024;

/// What the index keeps about the content of a photo.
#[derive(Debug, Clone)]
pub struct PhotoDetails {
    /// `None` if the camera did not record a usable date.
    pub taken: Option<CaptureDate>,
    /// Size once upright, which is not always the stored size.
    pub width: u32,
    pub height: u32,
    /// The end of the file is missing: only part of the photo is visible.
    pub incomplete: bool,
}

#[derive(Debug)]
pub struct AnalysedPhoto {
    pub details: PhotoDetails,
    /// JPEG file content.
    pub thumbnail: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    #[error("format non reconnu, ou pas encore pris en charge")]
    UnsupportedFormat,
    #[error("image trop grande pour être décodée")]
    TooLarge,
    #[error("image illisible ou abîmée ({0})")]
    Corrupt(ImageError),
    #[error("image illisible : le décodeur s'est arrêté brutalement")]
    DecoderCrashed,
}

impl From<ImageError> for MediaError {
    fn from(error: ImageError) -> Self {
        match error {
            ImageError::Unsupported(_) => Self::UnsupportedFormat,
            ImageError::Limits(_) => Self::TooLarge,
            error => Self::Corrupt(error),
        }
    }
}

pub fn analyse(content: &[u8]) -> Result<AnalysedPhoto, MediaError> {
    // A bug in a decoder must cost one photo, not the whole scan.
    panic::catch_unwind(AssertUnwindSafe(|| decode(content)))
        .unwrap_or(Err(MediaError::DecoderCrashed))
}

/// The whole photo, upright, at its full size.
pub fn upright_pixels(content: &[u8]) -> Result<RgbImage, MediaError> {
    panic::catch_unwind(AssertUnwindSafe(|| Ok(upright(content)?.0)))
        .unwrap_or(Err(MediaError::DecoderCrashed))
}

/// The face of this frame, given in shares of the sides of the upright photo, as
/// the content of a square JPEG file.
pub fn portrait(content: &[u8], frame: &Frame) -> Result<Vec<u8>, MediaError> {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let (photo, icc_profile) = upright(content)?;
        let square = face::portrait(frame, photo.width(), photo.height())
            .ok_or(MediaError::UnsupportedFormat)?;
        let part = imageops::crop_imm(&photo, square.left, square.top, square.side, square.side);
        let side = square.side.min(PORTRAIT_SIDE);
        let small = imageops::thumbnail(&*part, side, side);
        Ok(encode_jpeg(&small, icc_profile)?)
    }))
    .unwrap_or(Err(MediaError::DecoderCrashed))
}

/// With its colour profile, if it is one to keep.
fn upright(content: &[u8]) -> Result<(RgbImage, Option<Vec<u8>>), MediaError> {
    let mut decoder = decoder(reader(content)?)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let icc_profile = icc_profile(&mut decoder);
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok((flatten(image), icc_profile))
}

fn icc_profile(decoder: &mut impl ImageDecoder) -> Option<Vec<u8>> {
    decoder
        .icc_profile()
        .ok()
        .flatten()
        .filter(|profile| is_small_rgb_profile(profile))
}

fn reader(content: &[u8]) -> Result<ImageReader<Cursor<&[u8]>>, MediaError> {
    // The format comes from the content: extensions are sometimes wrong.
    Ok(ImageReader::new(Cursor::new(content))
        .with_guessed_format()
        .map_err(ImageError::IoError)?)
}

fn decoder<'a>(
    reader: ImageReader<Cursor<&'a [u8]>>,
) -> Result<impl ImageDecoder + 'a, MediaError> {
    let decoder = reader.into_decoder()?;
    if decoder.total_bytes() > MAX_DECODED_BYTES {
        return Err(MediaError::TooLarge);
    }
    Ok(decoder)
}

fn decode(content: &[u8]) -> Result<AnalysedPhoto, MediaError> {
    let reader = reader(content)?;
    // The PNG decoder already refuses files that are cut short.
    let incomplete = reader.format() == Some(ImageFormat::Jpeg) && !jpeg::is_complete(content);
    let mut decoder = decoder(reader)?;

    // Damaged metadata must not hide a photo that can still be displayed.
    let taken = decoder
        .exif_metadata()
        .ok()
        .flatten()
        .and_then(capture_date);
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let icc_profile = icc_profile(&mut decoder);

    let image = DynamicImage::from_decoder(decoder)?;
    let (stored_width, stored_height) = (image.width(), image.height());
    let mut small = shrink(image);
    small.apply_orientation(orientation);

    let (width, height) = if swaps_sides(orientation) {
        (stored_height, stored_width)
    } else {
        (stored_width, stored_height)
    };
    Ok(AnalysedPhoto {
        details: PhotoDetails {
            taken,
            width,
            height,
            incomplete,
        },
        thumbnail: encode_jpeg(&flatten(small), icc_profile)?,
    })
}

fn capture_date(exif_block: Vec<u8>) -> Option<CaptureDate> {
    let exif = exif::Reader::new().read_raw(exif_block).ok()?;
    // Tag::DateTime is left out: editing software changes it.
    [Tag::DateTimeOriginal, Tag::DateTimeDigitized]
        .into_iter()
        .find_map(|tag| match &exif.get_field(tag, In::PRIMARY)?.value {
            Value::Ascii(lines) => {
                CaptureDate::from_exif(std::str::from_utf8(lines.first()?).ok()?)
            }
            _ => None,
        })
}

fn shrink(image: DynamicImage) -> DynamicImage {
    if image.width().max(image.height()) <= THUMBNAIL_SIDE {
        return image;
    }
    image.thumbnail(THUMBNAIL_SIDE, THUMBNAIL_SIDE)
}

fn swaps_sides(orientation: Orientation) -> bool {
    matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    )
}

/// JPEG has no transparency: shows transparent images over white.
fn flatten(image: DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.into_rgb8();
    }
    let source = image.into_rgba8();
    RgbImage::from_fn(source.width(), source.height(), |x, y| {
        let [red, green, blue, alpha] = source.get_pixel(x, y).0;
        let over_white = |channel: u8| {
            let (channel, alpha) = (u16::from(channel), u16::from(alpha));
            ((channel * alpha + 255 * (255 - alpha)) / 255) as u8
        };
        Rgb([red, green, blue].map(over_white))
    })
}

/// Thumbnails are RGB, so a grey or CMYK profile would give wrong colours.
fn is_small_rgb_profile(profile: &[u8]) -> bool {
    // Bytes 16 to 19 of an ICC profile name its colour space.
    profile.len() <= MAX_ICC_PROFILE_BYTES && profile.get(16..20) == Some(b"RGB ")
}

/// Keeps the colour profile, without which photos from recent phones look dull.
fn encode_jpeg(image: &RgbImage, icc_profile: Option<Vec<u8>>) -> Result<Vec<u8>, ImageError> {
    let mut content = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut content, THUMBNAIL_QUALITY);
    if let Some(profile) = icc_profile {
        encoder
            .set_icc_profile(profile)
            .map_err(ImageError::Unsupported)?;
    }
    encoder.encode_image(image)?;
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TestPhoto, png};

    fn thumbnail(photo: &AnalysedPhoto) -> RgbImage {
        image::load_from_memory(&photo.thumbnail)
            .unwrap()
            .into_rgb8()
    }

    #[test]
    fn reads_date_and_size_and_shrinks_the_photo() {
        let content = TestPhoto::new(1200, 800)
            .taken("2019:07:14 10:30:00")
            .jpeg();
        let photo = analyse(&content).unwrap();

        assert_eq!(
            photo.details.taken.as_ref().unwrap().as_str(),
            "2019-07-14T10:30:00"
        );
        assert_eq!((photo.details.width, photo.details.height), (1200, 800));
        assert_eq!(thumbnail(&photo).dimensions(), (480, 320));
    }

    #[test]
    fn small_photo_without_date_is_not_enlarged() {
        let photo = analyse(&TestPhoto::new(60, 40).jpeg()).unwrap();
        assert_eq!(photo.details.taken, None);
        assert_eq!(thumbnail(&photo).dimensions(), (60, 40));
    }

    #[test]
    fn sideways_photo_is_turned_upright() {
        // Test photos are red on the left half. Orientation 6 asks for a quarter
        // turn clockwise, which brings the left side to the top.
        let content = TestPhoto::new(80, 40).orientation(6).jpeg();
        let photo = analyse(&content).unwrap();
        assert_eq!((photo.details.width, photo.details.height), (40, 80));

        let thumbnail = thumbnail(&photo);
        assert_eq!(thumbnail.dimensions(), (40, 80));
        let (top, bottom) = (thumbnail.get_pixel(20, 10), thumbnail.get_pixel(20, 70));
        assert!(top[0] > 200 && top[2] < 60, "top is not red: {top:?}");
        assert!(
            bottom[2] > 200 && bottom[0] < 60,
            "bottom is not blue: {bottom:?}"
        );
    }

    #[test]
    fn pixels_are_upright_and_not_reduced() {
        let content = TestPhoto::new(800, 400).orientation(6).jpeg();
        let pixels = upright_pixels(&content).unwrap();
        assert_eq!(pixels.dimensions(), (400, 800));
        assert!(pixels.get_pixel(200, 100)[0] > 200, "top is not red");
        assert!(upright_pixels(b"this is not a photo").is_err());
    }

    #[test]
    fn a_portrait_is_cut_out_of_the_upright_photo() {
        // Red, then blue under it, once upright: 400 by 800.
        let content = TestPhoto::new(800, 400).orientation(6).jpeg();
        let frame = |top| Frame {
            left: 0.4,
            top,
            width: 0.25,
            height: 0.125,
        };
        for (top, colour) in [(0.1, 0), (0.8, 2)] {
            let portrait = portrait(&content, &frame(top)).unwrap();
            let portrait = image::load_from_memory(&portrait).unwrap().into_rgb8();
            assert_eq!(portrait.dimensions(), (160, 160));
            assert!(portrait.get_pixel(80, 80)[colour] > 200);
        }
        let large = TestPhoto::new(1200, 1200).jpeg();
        let whole = Frame {
            left: 0.0,
            top: 0.0,
            width: 1.0,
            height: 1.0,
        };
        let portrait = portrait(&large, &whole).unwrap();
        let portrait = image::load_from_memory(&portrait).unwrap();
        assert_eq!((portrait.width(), portrait.height()), (240, 240));
    }

    #[test]
    fn keeps_rgb_colour_profiles_only() {
        let profile = |space: &[u8; 4]| [&[0; 16], space.as_slice(), &[0; 108]].concat();
        for (space, kept) in [(b"RGB ", true), (b"GRAY", false)] {
            let content = TestPhoto::new(60, 40).icc_profile(profile(space)).jpeg();
            let photo = analyse(&content).unwrap();
            let mut decoder = ImageReader::new(Cursor::new(&photo.thumbnail))
                .with_guessed_format()
                .unwrap()
                .into_decoder()
                .unwrap();
            assert_eq!(decoder.icc_profile().unwrap().is_some(), kept);
        }
    }

    #[test]
    fn transparent_png_is_shown_over_white() {
        let photo = analyse(&png(10, 10, [0, 0, 0, 0])).unwrap();
        assert!(thumbnail(&photo).get_pixel(5, 5)[0] > 250);
    }

    #[test]
    fn photo_cut_short_is_shown_but_reported() {
        let mut content = TestPhoto::new(600, 400).jpeg();
        assert!(!analyse(&content).unwrap().details.incomplete);

        content.truncate(content.len() / 2);
        assert!(analyse(&content).unwrap().details.incomplete);

        let mut png = png(50, 50, [10, 20, 30, 255]);
        png.truncate(png.len() / 2);
        assert!(analyse(&png).is_err());
    }

    #[test]
    fn damaged_or_unknown_content_is_an_error() {
        let mut truncated = TestPhoto::new(200, 200).jpeg();
        truncated.truncate(100);
        assert!(analyse(&truncated).is_err());
        assert!(analyse(b"").is_err());
        assert!(matches!(
            analyse(b"this is not a photo"),
            Err(MediaError::UnsupportedFormat)
        ));
    }
}
