//! Rules of an import: which files must be read to know whether they are new,
//! where they go, and how to recognise a copy.

use std::collections::{HashMap, HashSet};

use crate::inventory::FileStamp;
use crate::portable_name::numbered_name;
use crate::relative_path::RelativePath;

/// Tells, for each size of the files to import, whether that file must be
/// compared by its content.
///
/// Two files of different sizes cannot be identical. So a file whose size is
/// found neither in the library nor elsewhere in the sources is new for certain,
/// and does not have to be read before the copy.
pub fn must_compare(sizes: &[u64], library: &HashSet<u64>) -> Vec<bool> {
    let mut occurrences: HashMap<u64, usize> = HashMap::new();
    for size in sizes {
        *occurrences.entry(*size).or_default() += 1;
    }
    sizes
        .iter()
        .map(|size| library.contains(size) || occurrences[size] > 1)
        .collect()
}

/// Where each file goes, in the order given: the folders of its source are kept,
/// under `folder`. A file comes with the position of its source in `sources`,
/// which holds their names.
///
/// With several sources, each gets a folder of its own. No two files get the
/// same place, even on Windows where "A.jpg" is also "a.jpg".
pub fn destinations(
    folder: &RelativePath,
    sources: &[String],
    files: &[(usize, &RelativePath)],
) -> Vec<RelativePath> {
    let mut taken = HashSet::new();
    let roots: Vec<_> = match sources {
        [_] => vec![folder.clone()],
        _ => sources
            .iter()
            .map(|name| free_child(folder, name, &mut taken))
            .collect(),
    };
    files
        .iter()
        .map(|(source, path)| {
            let parent = path
                .folder()
                .split('/')
                .filter(|name| !name.is_empty())
                .fold(roots[*source].clone(), |parent, name| {
                    parent.portable_child(name)
                });
            free_child(&parent, path.file_name(), &mut taken)
        })
        .collect()
}

/// Finds a free place in this folder, and reserves it.
fn free_child(folder: &RelativePath, name: &str, taken: &mut HashSet<String>) -> RelativePath {
    let mut child = folder.portable_child(name);
    let mut number = 2;
    while !taken.insert(child.as_str().to_lowercase()) {
        child = folder.portable_child(&numbered_name(name, number));
        number += 1;
    }
    child
}

/// The least precise date of a common disk: 2 seconds, on FAT memory cards.
const DATE_PRECISION_NS: u64 = 2_000_000_000;

/// Whether a file found at the place of a copy is that copy. The disk may have
/// rounded its date.
pub fn is_copy(original: FileStamp, found: FileStamp) -> bool {
    original.size == found.size
        && original.modified_ns.abs_diff(found.modified_ns) <= DATE_PRECISION_NS
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn path(text: &str) -> RelativePath {
        RelativePath::new(Path::new(text)).unwrap()
    }

    fn places(sources: &[&str], files: &[(usize, &str)]) -> Vec<String> {
        let sources: Vec<_> = sources.iter().map(|name| (*name).to_owned()).collect();
        let paths: Vec<_> = files.iter().map(|(_, file)| path(file)).collect();
        let files: Vec<_> = files
            .iter()
            .map(|(source, _)| *source)
            .zip(&paths)
            .collect();
        let places = destinations(&path("Import"), &sources, &files);
        places.iter().map(RelativePath::to_string).collect()
    }

    #[test]
    fn folders_of_a_single_source_are_kept() {
        let files = [(0, "DCIM/Camera/a.jpg"), (0, "DCIM/a.jpg"), (0, "a.jpg")];
        assert_eq!(
            places(&["E"], &files),
            [
                "Import/DCIM/Camera/a.jpg",
                "Import/DCIM/a.jpg",
                "Import/a.jpg"
            ]
        );
    }

    #[test]
    fn several_sources_do_not_mix() {
        let files = [(0, "a.jpg"), (1, "a.jpg"), (2, "x/a.jpg")];
        assert_eq!(
            places(&["DCIM", "dcim", "Photos"], &files),
            [
                "Import/DCIM/a.jpg",
                "Import/dcim (2)/a.jpg",
                "Import/Photos/x/a.jpg"
            ]
        );
    }

    /// Possible on Linux, but not on Windows.
    #[test]
    fn names_are_made_valid_and_different_on_every_system() {
        let files = ["10:30.jpg", "10?30.jpg", "x:/A.jpg", "x?/a.jpg"];
        let paths = files.map(|file| {
            let names = file.split('/').map(str::to_owned).collect::<Vec<_>>();
            // Written as Linux would: Windows cannot even name them.
            RelativePath::from_segments_for_test(&names)
        });
        let files: Vec<_> = paths.iter().map(|path| (0, path)).collect();
        let places = destinations(&path("Import"), &["E".to_owned()], &files);
        let places: Vec<_> = places.iter().map(RelativePath::as_str).collect();
        assert_eq!(
            places,
            [
                "Import/10_30.jpg",
                "Import/10_30 (2).jpg",
                "Import/x_/A.jpg",
                "Import/x_/a (2).jpg"
            ]
        );
    }

    #[test]
    fn a_copy_is_recognised_even_if_the_disk_rounds_its_date() {
        let stamp = |size, modified_ns| FileStamp { size, modified_ns };
        let original = stamp(10, 5_123_456_789);
        assert!(is_copy(original, original));
        assert!(is_copy(original, stamp(10, 4_000_000_000)));
        assert!(!is_copy(original, stamp(11, 5_123_456_789)));
        assert!(!is_copy(original, stamp(10, 9_000_000_000)));
    }

    #[test]
    fn only_a_size_met_nowhere_else_proves_that_a_file_is_new() {
        let library = HashSet::from([10, 20]);
        assert_eq!(
            must_compare(&[10, 30, 40, 40, 50], &library),
            [true, false, true, true, false]
        );
        assert!(must_compare(&[], &library).is_empty());
    }
}
