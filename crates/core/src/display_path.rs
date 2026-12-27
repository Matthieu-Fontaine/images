//! Absolute paths as the user knows them.

/// Hides the `\\?\` that Windows adds to canonical paths.
pub fn display_path(path: &str) -> String {
    if let Some(share) = path.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{share}");
    }
    path.strip_prefix(r"\\?\").unwrap_or(path).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_paths_are_shown_as_in_the_explorer() {
        assert_eq!(display_path(r"\\?\D:\sample"), r"D:\sample");
        assert_eq!(display_path(r"\\?\UNC\nas\photos"), r"\\nas\photos");
        assert_eq!(display_path("/home/photos"), "/home/photos");
    }
}
