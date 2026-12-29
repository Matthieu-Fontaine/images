//! What Android leaves among the photos of a phone, that the user never sees.

/// A folder or a file that is not a photo of the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leftover {
    /// A folder of reduced copies, made by the gallery.
    Thumbnails,
    /// Put in the trash by the user, or not completely written yet.
    Trashed,
}

/// Judges one name of a path. Other hidden folders are left to the user: some
/// applications keep real photos there.
pub fn leftover(name: &str) -> Option<Leftover> {
    if name == ".thumbnails" {
        Some(Leftover::Thumbnails)
    } else if name.starts_with(".trashed-") || name.starts_with(".pending-") {
        Some(Leftover::Trashed)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_android_makes_is_a_leftover() {
        assert_eq!(leftover(".thumbnails"), Some(Leftover::Thumbnails));
        let trashed = ".trashed-1769000000-20260101_120000.jpg";
        assert_eq!(leftover(trashed), Some(Leftover::Trashed));
        assert_eq!(
            leftover(".pending-1769000000-a.mp4"),
            Some(Leftover::Trashed)
        );
        for name in [
            "DCIM",
            ".Statuses",
            "thumbnails",
            "trashed-a.jpg",
            ".hidden.jpg",
        ] {
            assert_eq!(leftover(name), None, "{name}");
        }
    }
}
