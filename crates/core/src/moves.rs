//! Recognises photos moved or renamed outside the application.

use crate::relative_path::RelativePath;

/// Chooses which missing photo has become the one found at `new_path`.
///
/// All `candidates` have exactly the content of the new photo, so any choice is
/// correct for the image. When copies went missing together, matching names keep
/// each one's history with the most likely file: first a moved photo (same name),
/// then a renamed one (same folder).
pub fn choose_origin<Id: Copy>(
    new_path: &RelativePath,
    candidates: &[(Id, RelativePath)],
) -> Option<Id> {
    let same_name = |path: &RelativePath| path.file_name() == new_path.file_name();
    let same_folder = |path: &RelativePath| path.folder() == new_path.folder();

    candidates
        .iter()
        .find(|(_, path)| same_name(path))
        .or_else(|| candidates.iter().find(|(_, path)| same_folder(path)))
        .or_else(|| candidates.first())
        .map(|(id, _)| *id)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn path(text: &str) -> RelativePath {
        RelativePath::new(Path::new(text)).unwrap()
    }

    #[test]
    fn prefers_same_name_then_same_folder() {
        let candidates = [
            (1, path("x/other.jpg")),
            (2, path("new/renamed.jpg")),
            (3, path("old/a.jpg")),
        ];
        assert_eq!(choose_origin(&path("new/a.jpg"), &candidates), Some(3));
        assert_eq!(choose_origin(&path("new/b.jpg"), &candidates), Some(2));
        assert_eq!(choose_origin(&path("z/b.jpg"), &candidates), Some(1));
        assert_eq!(choose_origin::<i32>(&path("z/b.jpg"), &[]), None);
    }
}
