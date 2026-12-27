//! Detects JPEG files whose end is missing, typically after an interrupted copy.
//! The decoder accepts them and silently fills the missing part with grey.

const END_OF_IMAGE: u8 = 0xD9;
const START_OF_SCAN: u8 = 0xDA;

/// Tells whether the main image reaches its end marker.
///
/// Searching for the marker's two bytes is not enough: the small preview stored
/// in the header has one too. So this follows the structure of the file. What
/// comes after the image, such as the clip of a "motion photo", is ignored.
pub fn is_complete(content: &[u8]) -> bool {
    // Skips the two bytes that start every JPEG file.
    let mut position = 2;
    while let Some(marker) = next_marker(content, &mut position) {
        if marker == END_OF_IMAGE {
            return true;
        }
        // Every other segment starts with its length, on two bytes.
        let Some(&[high, low]) = content.get(position..position + 2) else {
            return false;
        };
        position += usize::from(u16::from_be_bytes([high, low]));
        if marker == START_OF_SCAN {
            skip_pixels(content, &mut position);
        }
    }
    false
}

/// Reads a marker: 0xFF, possibly repeated, then a code.
fn next_marker(content: &[u8], position: &mut usize) -> Option<u8> {
    loop {
        let byte = *content.get(*position)?;
        *position += 1;
        if byte != 0xFF {
            // Stray bytes between segments are tolerated, as the decoder does.
            continue;
        }
        while *content.get(*position)? == 0xFF {
            *position += 1;
        }
        let code = content[*position];
        *position += 1;
        if code != 0 {
            return Some(code);
        }
    }
}

/// Moves to the next real marker. Within pixels, 0xFF 0x00 stands for a plain
/// 0xFF, and 0xD0 to 0xD7 are synchronisation points.
fn skip_pixels(content: &[u8], position: &mut usize) {
    while let Some(pair) = content.get(*position..*position + 2) {
        if pair[0] == 0xFF && !matches!(pair[1], 0x00 | 0xD0..=0xD7) {
            return;
        }
        *position += 1;
    }
    *position = content.len();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestPhoto;

    #[test]
    fn recognises_missing_end_wherever_the_file_is_cut() {
        let content = TestPhoto::new(200, 200).taken("2019:07:14 10:30:00").jpeg();
        assert!(is_complete(&content));
        for length in 0..content.len() {
            assert!(!is_complete(&content[..length]), "cut at {length}");
        }
    }

    #[test]
    fn preview_inside_the_header_is_not_the_end_of_the_photo() {
        let preview = TestPhoto::new(16, 16).jpeg();
        let photo = TestPhoto::new(200, 200).jpeg();
        let length = u16::try_from(preview.len() + 2).unwrap().to_be_bytes();
        let content = [&photo[..2], &[0xFF, 0xE1], &length, &preview, &photo[2..]].concat();

        assert!(is_complete(&content));
        assert!(!is_complete(&content[..content.len() - 2]));
    }

    #[test]
    fn data_after_the_photo_is_ignored() {
        let mut content = TestPhoto::new(20, 20).jpeg();
        content.extend_from_slice(b"video clip");
        assert!(is_complete(&content));
    }
}
