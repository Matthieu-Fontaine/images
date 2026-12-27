//! Small files that other programs keep next to a photo, such as edits.
//!
//! `IMG_1.aae` (iPhone edits), `IMG_1.xmp` and `IMG_1.jpg.xmp` go with
//! `IMG_1.jpg`. Case does not matter.

/// Name of what this file goes with, to be found among [`photo_keys`]. `None` if
/// it is not that kind of file.
pub fn companion_key(file_name: &str) -> Option<String> {
    let (name, extension) = file_name.rsplit_once('.')?;
    let is_companion =
        extension.eq_ignore_ascii_case("aae") || extension.eq_ignore_ascii_case("xmp");
    is_companion.then(|| name.to_lowercase())
}

/// The names under which files can go with this photo.
pub fn photo_keys(file_name: &str) -> [String; 2] {
    let stem = file_name
        .rsplit_once('.')
        .map_or(file_name, |(stem, _)| stem);
    [stem.to_lowercase(), file_name.to_lowercase()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_edits_with_the_same_name_go_with_a_photo() {
        let keys = photo_keys("IMG_1.jpg");
        let goes_with = |other| companion_key(other).is_some_and(|key| keys.contains(&key));
        for other in ["IMG_1.AAE", "img_1.xmp", "IMG_1.jpg.xmp"] {
            assert!(goes_with(other), "{other}");
        }
        for other in ["IMG_1.jpg", "IMG_1.mov", "IMG_10.aae", "IMG_1", "aae"] {
            assert!(!goes_with(other), "{other}");
        }
    }
}
