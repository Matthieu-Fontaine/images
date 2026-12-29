//! Names the application may give to a file or folder.

/// Names Windows reserves for devices, whatever their extension.
const RESERVED: [&str; 4] = ["con", "prn", "aux", "nul"];

/// Whether both Windows and Linux accept this name. The library must be able to
/// go from one to the other, so the strictest rules apply everywhere.
pub fn is_portable_name(name: &str) -> bool {
    !name.is_empty()
        // Limit of Linux, in bytes. The one of Windows is never stricter.
        && name.len() <= 255
        && !name.contains(is_forbidden)
        // Windows silently removes these, which would give another name. This
        // also rejects "." and "..".
        && !name.ends_with(['.', ' '])
        && !is_reserved(name)
}

/// The closest name that both systems accept. Only a name that is too long stays
/// refused: shortening it could make two files look like one.
pub fn portable_version(name: &str) -> String {
    let mut portable = name.replace(is_forbidden, "_");
    if portable.ends_with(['.', ' ']) {
        portable.pop();
        portable.push('_');
    }
    if portable.is_empty() || is_reserved(&portable) {
        portable.insert(0, '_');
    }
    portable
}

/// `photo.jpg` and 2 give `photo (2).jpg`, as the Windows explorer does.
pub fn numbered_name(name: &str, number: u32) -> String {
    match name.rsplit_once('.') {
        Some((stem, extension)) => format!("{stem} ({number}).{extension}"),
        None => format!("{name} ({number})"),
    }
}

fn is_forbidden(character: char) -> bool {
    character.is_control()
        || matches!(
            character,
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
        )
}

fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    let stem = stem.trim_end().to_ascii_lowercase();
    let is_port = |port: &str| {
        stem.strip_prefix(port)
            .is_some_and(|number| matches!(number.as_bytes(), [b'1'..=b'9']))
    };
    RESERVED.contains(&stem.as_str()) || is_port("com") || is_port("lpt")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_names_are_accepted() {
        for name in [
            "Été 2020",
            "photo (2).jpg",
            ".hidden",
            "a.b.c",
            "Console",
            "com10",
        ] {
            assert!(is_portable_name(name), "{name}");
        }
    }

    #[test]
    fn the_number_goes_before_the_extension() {
        assert_eq!(numbered_name("photo.jpg", 2), "photo (2).jpg");
        assert_eq!(numbered_name("a.b.jpg", 3), "a.b (3).jpg");
    }

    #[test]
    fn names_refused_by_either_system_are_rejected() {
        for name in [
            "", ".", "..", "a/b", "a\\b", "10:30", "what?", "tab\t", "end.", "end ", "CON",
            "nul.jpg", "Com1",
        ] {
            assert!(!is_portable_name(name), "{name:?}");
            let portable = portable_version(name);
            assert!(is_portable_name(&portable), "{name:?} gave {portable:?}");
        }
        assert_eq!(portable_version("10:30.jpg"), "10_30.jpg");
        assert_eq!(portable_version("Été (2).jpg"), "Été (2).jpg");
        assert!(!is_portable_name(&"é".repeat(128)));
    }
}
