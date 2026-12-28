//! Creates a library of artificial photos, to measure the application on many
//! files without using the real collection:
//!
//! ```sh
//! cargo run --release -p photo-app --example generate_library -- <new folder> <count>
//! ```
//!
//! Two runs with the same count give the same files.
#![expect(
    clippy::disallowed_methods,
    reason = "creates files, only inside a folder it has just created"
)]

use std::error::Error;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use exif::experimental::Writer;
use exif::{Field, In, Rational, Tag, Value};
use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage};

/// Encoding is slow, so photos share these images. Their metadata makes each
/// file unique all the same.
const IMAGE_COUNT: usize = 100;
const PHOTOS_PER_FOLDER: usize = 250;
/// One photo in this many is an exact copy of the previous one.
const COPY_EVERY: usize = 100;
/// One stray document for this many photos; the application must ignore them.
const DOCUMENT_EVERY: usize = 1000;
/// One photo in this many has a position, except those without signal.
const POSITION_EVERY: usize = 3;
/// Among them, one in this many has the (0, 0) of a device without signal,
/// which the application must not count.
const NO_SIGNAL_EVERY: usize = 20;
/// Well-known cities, in hundredths of a degree: north, then east.
const PLACES: [(i32, i32); 8] = [
    (4886, 235),
    (4576, 484),
    (4330, 537),
    (4839, -449),
    (4071, -7401),
    (3568, 13969),
    (-3387, 15121),
    (-2291, -4317),
];
const THREADS: usize = 4;

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [folder, count] = arguments.as_slice() else {
        return Err("usage: generate_library <new folder> <count>".into());
    };
    let (folder, count) = (Path::new(folder), count.parse::<usize>()?);

    // Fails if the folder exists: this tool can never write into a real library.
    fs::create_dir(folder).map_err(|error| format!("{} : {error}", folder.display()))?;

    let images = (0..IMAGE_COUNT)
        .map(|index| encode(index as u32))
        .collect::<Result<Vec<_>, _>>()?;
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        let workers: Vec<_> = (0..THREADS)
            .map(|_| {
                scope.spawn(|| -> Result<(), String> {
                    loop {
                        // Whole folders, so that threads never share one.
                        let first = next.fetch_add(PHOTOS_PER_FOLDER, Ordering::Relaxed);
                        if first >= count {
                            return Ok(());
                        }
                        let last = (first + PHOTOS_PER_FOLDER).min(count);
                        write_folder(folder, first..last, &images)
                            .map_err(|error| error.to_string())?;
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().map_err(|_| "a thread stopped abruptly")??;
        }
        Ok::<_, Box<dyn Error>>(())
    })?;
    let located =
        (0..count).filter(|&index| place(source_of(index)).is_some_and(|it| it != (0, 0)));
    println!(
        "{count} photos created in {}, {} with a position",
        folder.display(),
        located.count()
    );
    Ok(())
}

fn write_folder(
    root: &Path,
    photos: std::ops::Range<usize>,
    images: &[Vec<u8>],
) -> Result<(), Box<dyn Error>> {
    let number = photos.start / PHOTOS_PER_FOLDER;
    let folder = root
        .join(format!("{}", 2005 + number % 20))
        .join(format!("Dossier n° {number}"));
    fs::create_dir_all(&folder)?;

    for index in photos {
        let source = source_of(index);
        let content = with_metadata(&images[source % images.len()], source)?;
        fs::write(folder.join(format!("IMG_{index:06}.jpg")), content)?;
        if index % DOCUMENT_EVERY == 0 {
            fs::write(folder.join(format!("Notes {index}.pdf")), b"not a photo")?;
        }
    }
    Ok(())
}

/// A copy has the content of the previous photo under its own name.
fn source_of(index: usize) -> usize {
    if index % COPY_EVERY == COPY_EVERY - 1 {
        index - 1
    } else {
        index
    }
}

/// Invented place of a photo, in hundredths of a degree, around a city.
fn place(index: usize) -> Option<(i32, i32)> {
    if !index.is_multiple_of(POSITION_EVERY) {
        return None;
    }
    let number = index / POSITION_EVERY;
    if number % NO_SIGNAL_EVERY == NO_SIGNAL_EVERY - 1 {
        return Some((0, 0));
    }
    let (north, east) = PLACES[number % PLACES.len()];
    let shift = |step: usize| (number * step % 41) as i32 - 20;
    Some((north + shift(7), east + shift(11)))
}

/// A gradient with some grain. Small, so that 100,000 files fit in about 6 GB:
/// these photos measure the effect of their number, not of their size.
fn encode(seed: u32) -> Result<Vec<u8>, image::ImageError> {
    let (width, height) = if seed.is_multiple_of(4) {
        (480, 640)
    } else {
        (640, 480)
    };
    let mut noise = seed.wrapping_mul(2_654_435_761) | 1;
    let image = RgbImage::from_fn(width, height, |x, y| {
        // "xorshift": a tiny generator, good enough for grain.
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        let grain = noise % 24;
        let channel = |start: u32, position: u32, length: u32| {
            ((start + position * 120 / length + grain) % 256) as u8
        };
        Rgb([
            channel(seed * 37 % 110, x, width),
            channel(seed * 59 % 110, y, height),
            channel(seed * 83 % 110, x + y, width + height),
        ])
    });
    let mut content = Vec::new();
    image.write_with_encoder(JpegEncoder::new_with_quality(&mut content, 80))?;
    Ok(content)
}

/// Inserts a capture date, a unique description and sometimes a position at the start of a JPEG file.
fn with_metadata(jpeg: &[u8], index: usize) -> Result<Vec<u8>, Box<dyn Error>> {
    let field = |tag, value| Field {
        tag,
        ifd_num: In::PRIMARY,
        value,
    };
    let text = |text: String| Value::Ascii(vec![text.into_bytes()]);
    // Scattered over 20 years. 7919 is prime with every range used here, so
    // neighbouring photos do not follow a visible pattern.
    let step = index * 7919;
    let date = format!(
        "{}:{:02}:{:02} {:02}:{:02}:{:02}",
        2005 + step / 336 % 20,
        1 + step / 28 % 12,
        1 + step % 28,
        index % 24,
        index % 60,
        index / 60 % 60
    );
    let mut fields = vec![
        field(Tag::ImageDescription, text(format!("Photo {index}"))),
        field(Tag::DateTimeOriginal, text(date)),
    ];
    if let Some((north, east)) = place(index) {
        // Degrees, minutes and seconds; decimal degrees are allowed.
        let angle = |hundredths: i32| {
            let numbers = [(hundredths.unsigned_abs(), 100), (0, 1), (0, 1)];
            Value::Rational(numbers.map(Rational::from).to_vec())
        };
        let side = |value, positive: &str, negative: &str| {
            text(if value < 0 { negative } else { positive }.to_owned())
        };
        fields.extend([
            field(Tag::GPSLatitudeRef, side(north, "N", "S")),
            field(Tag::GPSLatitude, angle(north)),
            field(Tag::GPSLongitudeRef, side(east, "E", "W")),
            field(Tag::GPSLongitude, angle(east)),
        ]);
    }
    let mut writer = Writer::new();
    for field in &fields {
        writer.push_field(field);
    }
    let mut block = Cursor::new(Vec::new());
    writer.write(&mut block, false)?;

    let block = [b"Exif\0\0", block.get_ref().as_slice()].concat();
    let length = u16::try_from(block.len() + 2)?.to_be_bytes();
    Ok([&jpeg[..2], &[0xFF, 0xE1], &length, &block, &jpeg[2..]].concat())
}
