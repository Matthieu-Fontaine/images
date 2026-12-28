//! Decides which files the application is allowed to care about.

/// The kinds of files the library manages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Photo,
    Video,
}

impl MediaKind {
    /// Classifies a file from its extension, given without the dot.
    ///
    /// Returns `None` for anything that is neither a photo nor a video, which
    /// means the application must leave that file alone.
    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension.to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" | "png" | "heic" | "heif" => Some(Self::Photo),
            "mp4" | "mov" | "m4v" | "avi" | "mkv" | "mpg" | "mpeg" | "wmv" => Some(Self::Video),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_photos_and_videos_whatever_the_case() {
        assert_eq!(MediaKind::from_extension("jpg"), Some(MediaKind::Photo));
        assert_eq!(MediaKind::from_extension("HEIC"), Some(MediaKind::Photo));
        assert_eq!(MediaKind::from_extension("Mp4"), Some(MediaKind::Video));
        assert_eq!(MediaKind::from_extension("mpg"), Some(MediaKind::Video));
    }

    #[test]
    fn ignores_stray_documents() {
        for extension in ["pdf", "docx", "txt", ""] {
            assert_eq!(MediaKind::from_extension(extension), None, "{extension}");
        }
    }
}
