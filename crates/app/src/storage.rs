//! How much room the application takes on the disk, besides the user's files.

use std::path::Path;

use serde::Serialize;
use walkdir::WalkDir;

use crate::folders;

/// In bytes. Everything but the faces can be made or installed again.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ApplicationSize {
    pub thumbnails: u64,
    /// What is known of the photos and videos, and of the phones.
    pub index: u64,
    /// With their names and the corrections.
    pub faces: u64,
    pub models: u64,
}

impl ApplicationSize {
    /// Goes through every thumbnail: a fraction of a second for tens of thousands,
    /// too long to be asked for every second.
    pub fn measure(data_dir: &Path, thumbnails: &Path, faces: &Path) -> Self {
        Self {
            thumbnails: size_of(thumbnails, &[]),
            // The other two can be inside.
            index: size_of(data_dir, &[thumbnails, faces]),
            faces: size_of(faces, &[]),
            models: folders::models().map_or(0, |folder| size_of(&folder, &[])),
        }
    }
}

/// A folder that does not exist takes no room. A file that disappears meanwhile,
/// as temporary ones do, does not count.
fn size_of(folder: &Path, except: &[&Path]) -> u64 {
    WalkDir::new(folder)
        .into_iter()
        .filter_entry(|entry| !except.contains(&entry.path()))
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| entry.metadata().ok())
        .map(|metadata| metadata.len())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestFolder;

    #[test]
    fn each_file_is_counted_once_wherever_the_faces_are() {
        let data = TestFolder::new();
        data.write("thumbnails/ab/one.jpg", &[0; 100]);
        data.write("thumbnails/cd/two.jpg", &[0; 20]);
        data.write("index.sqlite", &[0; 7]);
        data.write("visages/faces.sqlite", &[0; 3]);
        let apart = TestFolder::new();
        apart.write("faces.sqlite", &[0; 5]);

        let measure = |faces: &Path| {
            let size =
                ApplicationSize::measure(data.path(), &data.path().join("thumbnails"), faces);
            (size.thumbnails, size.index, size.faces)
        };
        assert_eq!(measure(&data.path().join("visages")), (120, 7, 3));
        assert_eq!(measure(apart.path()), (120, 10, 5));
        assert_eq!(measure(&data.path().join("absent")), (120, 10, 0));
    }
}
