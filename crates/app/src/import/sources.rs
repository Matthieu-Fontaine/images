//! The places an import reads.

use std::io;
use std::path::{Path, PathBuf};

use super::source::{Folder, Source, shown};
use crate::originals;
use crate::scan::Location;

/// Why a choice of folders is refused, before reading anything.
#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("choisissez au moins un dossier à importer")]
    None,
    #[error("indiquez le chemin complet du dossier « {} »", shown(.0))]
    NotAbsolute(PathBuf),
    #[error("le dossier « {} » est inaccessible ({source})", shown(path))]
    Unreachable { path: PathBuf, source: io::Error },
    #[error("« {} » contient la bibliothèque ou en fait partie", shown(.0))]
    OverlapsLibrary(PathBuf),
    #[error("« {} » contient les données de l'application, pas des photos", shown(.0))]
    InsideData(PathBuf),
    #[error("« {} » est déjà compris dans « {} »", shown(inner), shown(outer))]
    Repeated { inner: PathBuf, outer: PathBuf },
}

/// Places outside the library, none of them inside another: each file is met
/// only once.
pub struct Sources(Vec<Box<dyn Source>>);

impl Sources {
    pub fn new(location: &Location, chosen: &[PathBuf]) -> Result<Self, SourceError> {
        if chosen.is_empty() {
            return Err(SourceError::None);
        }
        let mut folders: Vec<PathBuf> = Vec::new();
        for path in chosen {
            if !path.is_absolute() {
                return Err(SourceError::NotAbsolute(path.clone()));
            }
            // The canonical form sees through links, and through "d:" for "D:".
            let folder = path
                .canonicalize()
                .and_then(|folder| originals::check_root(&folder).map(|()| folder))
                .map_err(|source| SourceError::Unreachable {
                    path: path.clone(),
                    source,
                })?;
            if folder.starts_with(location.root()) || location.root().starts_with(&folder) {
                return Err(SourceError::OverlapsLibrary(folder));
            }
            if folder.starts_with(location.data_dir()) {
                return Err(SourceError::InsideData(folder));
            }
            for other in &folders {
                if let Some((inner, outer)) = nested(&folder, other) {
                    return Err(SourceError::Repeated {
                        inner: inner.to_owned(),
                        outer: outer.to_owned(),
                    });
                }
            }
            folders.push(folder);
        }
        let sources = folders.into_iter().map(|folder| {
            let source: Box<dyn Source> = Box::new(Folder::new(folder, location.data_dir()));
            source
        });
        Ok(Self(sources.collect()))
    }

    /// A single place that is not a folder of this computer, so it cannot contain
    /// the library.
    pub fn device(source: impl Source + 'static) -> Self {
        Self(vec![Box::new(source)])
    }

    /// `index` is that of [`SourceFile`](super::analysis::SourceFile).
    pub fn get(&self, index: usize) -> &dyn Source {
        self.0[index].as_ref()
    }

    pub fn iter(&self) -> impl Iterator<Item = &dyn Source> {
        self.0.iter().map(Box::as_ref)
    }

    /// What to call each of them in the library.
    pub fn names(&self) -> Vec<String> {
        self.iter().map(Source::name).collect()
    }
}

fn nested<'a>(one: &'a Path, other: &'a Path) -> Option<(&'a Path, &'a Path)> {
    if one.starts_with(other) {
        Some((one, other))
    } else if other.starts_with(one) {
        Some((other, one))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::tests::Fixture;
    use crate::test_support::TestFolder;

    #[test]
    fn folders_that_would_be_read_twice_or_contain_the_library_are_refused() {
        // The library is a subfolder, to have a folder that contains it.
        let mut fixture = Fixture::new(&["library/Été/a.jpg"]);
        let parent = fixture.root.clone();
        fixture.root = parent.join("library");
        let usb = TestFolder::new();
        usb.write("DCIM/Camera/a.jpg", b"a");
        let location = fixture.location();
        let choose = |folders: &[&Path]| {
            let folders: Vec<_> = folders.iter().map(|folder| folder.to_path_buf()).collect();
            Sources::new(&location, &folders)
        };

        let (all, camera) = (usb.path().to_owned(), usb.path().join("DCIM/Camera"));
        assert_eq!(choose(&[&camera]).unwrap().iter().count(), 1);

        assert!(matches!(choose(&[]), Err(SourceError::None)));
        for library in [&parent, &fixture.root, &fixture.root.join("Été")] {
            let refused = choose(&[library]);
            assert!(matches!(refused, Err(SourceError::OverlapsLibrary(_))));
        }
        for pair in [[&all, &camera], [&camera, &all], [&all, &all]] {
            let refused = choose(&[pair[0], pair[1]]);
            assert!(matches!(refused, Err(SourceError::Repeated { .. })));
        }
        let refused = choose(&[fixture.data.path()]);
        assert!(matches!(refused, Err(SourceError::InsideData(_))));
        let refused = choose(&[&all.join("unplugged")]);
        assert!(matches!(refused, Err(SourceError::Unreachable { .. })));
        let refused = choose(&[Path::new("DCIM")]);
        assert!(matches!(refused, Err(SourceError::NotAbsolute(_))));
    }

    /// A shortcut to the library must not hide that it is the library.
    #[test]
    fn a_link_to_the_library_is_refused() {
        let fixture = Fixture::new(&["a.jpg"]);
        let usb = TestFolder::new();
        usb.link_folder("link", &fixture.root);
        let refused = Sources::new(&fixture.location(), &[usb.path().join("link")]);
        assert!(matches!(refused, Err(SourceError::OverlapsLibrary(_))));
    }
}
