//! Location of a file inside the library, written the same way on every system.

use std::fmt;
use std::path::{Component, Path, PathBuf};

use crate::portable_name::portable_version;

/// A path relative to the library root, always separated by `/`.
///
/// Storing this form instead of an absolute Windows path is what will let the
/// library move to another disk or to Linux. Empty, it is the root itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelativePath(String);

impl RelativePath {
    /// Returns `None` if the path is not relative, goes up with `..`, or has a
    /// name that is not valid Unicode and could not be stored faithfully.
    pub fn new(path: &Path) -> Option<Self> {
        let mut names = Vec::new();
        for component in path.components() {
            match component {
                Component::Normal(name) => names.push(name.to_str()?),
                _ => return None,
            }
        }
        Some(Self(names.join("/")))
    }

    /// Names of the folders, then of the file.
    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }

    pub fn file_name(&self) -> &str {
        self.0.rsplit_once('/').map_or(&self.0, |(_, name)| name)
    }

    /// Path of the folder, empty for a file at the root of the library.
    pub fn folder(&self) -> &str {
        self.0.rsplit_once('/').map_or("", |(folder, _)| folder)
    }

    /// Path of something directly inside this folder. `None` if `name` is not a
    /// single name.
    pub fn child(&self, name: &str) -> Option<Self> {
        let name = Self::new(Path::new(name)).filter(|path| path.as_str() == name)?;
        if name.0.is_empty() || name.0.contains('/') {
            return None;
        }
        Some(if self.0.is_empty() {
            name
        } else {
            Self(format!("{}/{name}", self.0))
        })
    }

    /// Same, for a name that comes from another disk: adapted if one of the
    /// systems would refuse it.
    pub fn portable_child(&self, name: &str) -> Self {
        let name = portable_version(name);
        Self(if self.0.is_empty() {
            name
        } else {
            format!("{}/{name}", self.0)
        })
    }

    /// Same, for a name that comes from another device and is kept as it is, to
    /// find the file there again. This system may not accept it, so such a path
    /// must not be used on its disks. `None` if `name` is not a single name.
    pub fn foreign_child(&self, name: &str) -> Option<Self> {
        if matches!(name, "" | "." | "..") || name.contains('/') {
            return None;
        }
        Some(Self(if self.0.is_empty() {
            name.to_owned()
        } else {
            format!("{}/{name}", self.0)
        }))
    }

    /// Full path of the file on this system.
    pub fn under(&self, root: &Path) -> PathBuf {
        let mut native = root.to_owned();
        native.extend(self.segments());
        native
    }

    /// A path of another system, that this one may not be able to name.
    #[cfg(test)]
    pub fn from_segments_for_test(names: &[String]) -> Self {
        Self(names.join("/"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RelativePath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_slashes_on_every_system() {
        let native: std::path::PathBuf = ["Été 2020", "plage", "a.jpg"].iter().collect();
        let path = RelativePath::new(&native).unwrap();
        assert_eq!(path.as_str(), "Été 2020/plage/a.jpg");
    }

    #[test]
    fn a_child_is_directly_inside() {
        let root = RelativePath::new(Path::new("")).unwrap();
        let folder = root.child("Été").unwrap();
        assert_eq!(folder.child("a.jpg").unwrap().as_str(), "Été/a.jpg");
        for name in ["", ".", "..", "x/a.jpg", "/a.jpg", "a.jpg/"] {
            assert_eq!(folder.child(name), None, "{name}");
        }
    }

    #[test]
    fn full_path_starts_with_the_root() {
        let path = RelativePath::new(Path::new("Été/a.jpg")).unwrap();
        let expected = Path::new("library").join("Été").join("a.jpg");
        assert_eq!(path.under(Path::new("library")), expected);
    }

    #[test]
    fn separates_folder_and_name() {
        let nested = RelativePath::new(Path::new("a/b/c.jpg")).unwrap();
        assert_eq!((nested.folder(), nested.file_name()), ("a/b", "c.jpg"));
        let at_root = RelativePath::new(Path::new("c.jpg")).unwrap();
        assert_eq!((at_root.folder(), at_root.file_name()), ("", "c.jpg"));
    }

    #[test]
    fn rejects_paths_that_could_leave_the_library() {
        assert_eq!(RelativePath::new(Path::new("../a.jpg")), None);
        assert_eq!(RelativePath::new(Path::new("/a.jpg")), None);
    }

    #[test]
    fn names_of_another_device_are_kept_as_they_are() {
        let folder = RelativePath::default().foreign_child("DCIM").unwrap();
        for name in ["10:30.jpg", "a?.jpg", "fin.", r"a\b.jpg"] {
            let path = folder.foreign_child(name).unwrap();
            assert_eq!(path.as_str(), format!("DCIM/{name}"));
        }
        for name in ["", ".", "..", "a/b.jpg", "/"] {
            assert_eq!(folder.foreign_child(name), None, "{name}");
        }
    }
}
