//! Finds where a photo was taken, from the header of its file.

use std::io::{self, BufRead, Seek};
use std::panic::{self, AssertUnwindSafe};

use exif::{Exif, In, Tag, Value};
use photo_core::position::{ExifAngle, Position};

use super::jpeg;

/// Reads as little of the file as its format allows. HEIC works too, although
/// the application cannot display it yet.
///
/// `Ok(None)` means that the photo has no usable position, `Err` that the file
/// could not be read, so that the question remains open.
pub fn position(reader: &mut (impl BufRead + Seek)) -> io::Result<Option<Position>> {
    // A bug in the EXIF library must cost one position, not the whole scan.
    panic::catch_unwind(AssertUnwindSafe(|| find(reader))).unwrap_or(Ok(None))
}

fn find(reader: &mut (impl BufRead + Seek)) -> io::Result<Option<Position>> {
    let mut parser = exif::Reader::new();
    // One damaged field must not hide the position.
    parser.continue_on_error(true);

    let parsed = if reader.fill_buf()?.starts_with(&jpeg::START_OF_FILE) {
        // The library reads a JPEG file to its end when it has no EXIF block.
        match jpeg::exif_block(reader)? {
            Some(block) => parser.read_raw(block),
            None => return Ok(None),
        }
    } else {
        parser.read_from_container(reader)
    };
    match parsed.or_else(|error| error.distill_partial_result(|_| ())) {
        Ok(exif) => Ok(from_fields(&exif)),
        // The end of the file, met too early, is damage: trying again is useless.
        Err(exif::Error::Io(error)) if error.kind() != io::ErrorKind::UnexpectedEof => Err(error),
        Err(_) => Ok(None),
    }
}

fn from_fields(exif: &Exif) -> Option<Position> {
    Position::from_exif(
        angle(exif, Tag::GPSLatitude, Tag::GPSLatitudeRef)?,
        angle(exif, Tag::GPSLongitude, Tag::GPSLongitudeRef)?,
    )
}

fn angle(exif: &Exif, value: Tag, side: Tag) -> Option<ExifAngle<'_>> {
    let field = |tag| exif.get_field(tag, In::PRIMARY).map(|field| &field.value);
    let (Value::Rational(numbers), Value::Ascii(sides)) = (field(value)?, field(side)?) else {
        return None;
    };
    let &[degrees, minutes, seconds] = numbers.as_slice() else {
        return None;
    };
    Some(ExifAngle {
        degrees_minutes_seconds: [degrees.to_f64(), minutes.to_f64(), seconds.to_f64()],
        side: std::str::from_utf8(sides.first()?).ok()?,
    })
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read, SeekFrom};

    use super::*;
    use crate::test_support::{TestPhoto, png};

    fn read(content: &[u8]) -> Option<(f64, f64)> {
        let position = position(&mut Cursor::new(content)).unwrap()?;
        Some((position.latitude(), position.longitude()))
    }

    #[test]
    fn reads_the_position_of_jpeg_and_heic_photos() {
        let photo = TestPhoto::new(60, 40).position(-10.5, 20.25);
        assert_eq!(read(&photo.jpeg()), Some((-10.5, 20.25)));
        assert_eq!(read(&photo.heic()), Some((-10.5, 20.25)));
    }

    #[test]
    fn photos_without_a_usable_position() {
        let dated = TestPhoto::new(60, 40).taken("2019:07:14 10:30:00");
        assert_eq!(read(&dated.jpeg()), None);
        assert_eq!(read(&dated.heic()), None);
        assert_eq!(read(&TestPhoto::new(60, 40).jpeg()), None);
        assert_eq!(
            read(&TestPhoto::new(60, 40).position(0.0, 0.0).jpeg()),
            None
        );
        assert_eq!(read(&png(10, 10, [0; 4])), None);
        assert_eq!(read(b"this is not a photo"), None);
        assert_eq!(read(b""), None);
    }

    #[test]
    fn damaged_files_are_not_errors() {
        let photo = TestPhoto::new(60, 40).position(-10.5, 20.25);
        for content in [photo.jpeg(), photo.heic()] {
            for length in 0..content.len() {
                assert!(position(&mut Cursor::new(&content[..length])).is_ok());
            }
        }
    }

    /// A file on a disk that fails after its first bytes.
    struct FailingDisk(Cursor<Vec<u8>>, u64);

    impl Read for FailingDisk {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.0.position() >= self.1 {
                return Err(io::Error::other("unplugged"));
            }
            self.0.read(buffer)
        }
    }

    impl Seek for FailingDisk {
        fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
            self.0.seek(position)
        }
    }

    #[test]
    fn a_failing_disk_is_an_error_and_not_a_photo_without_position() {
        let photo = TestPhoto::new(60, 40).position(-10.5, 20.25);
        for content in [photo.jpeg(), photo.heic()] {
            let disk = FailingDisk(Cursor::new(content), 16);
            let mut reader = io::BufReader::with_capacity(16, disk);
            assert!(position(&mut reader).is_err());
        }
    }

    #[test]
    fn pixels_are_not_read() {
        // Anything read beyond the header would be an error.
        let content = TestPhoto::new(600, 400).jpeg();
        let header = content.len() as u64 / 2;
        let disk = FailingDisk(Cursor::new(content), header);
        let mut reader = io::BufReader::with_capacity(16, disk);
        assert_eq!(position(&mut reader).unwrap(), None);
    }
}
