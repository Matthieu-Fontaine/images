//! Prepares a move without touching anything: which folder is meant, and what
//! the user should know before confirming.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;

use photo_core::companion::{companion_key, photo_keys};
use photo_core::inventory::is_system_folder;
use photo_core::portable_name::{is_portable_name, numbered_name};
use photo_core::relative_path::RelativePath;

use super::files::{MoveError, is_absence};
use crate::originals;
use crate::scan::Location;

/// A folder of the library where photos can go.
#[derive(Debug, PartialEq, Eq)]
pub struct Folder {
    pub path: RelativePath,
    /// Created by the move, not before.
    pub is_new: bool,
}

/// What would happen to a photo.
#[derive(Debug, Default)]
pub struct Forecast {
    /// Why it would stay where it is.
    pub problem: Option<MoveError>,
    /// Under which it could move, when its own name is taken.
    pub free_name: Option<String>,
    /// Files that go with the photo, but that the application does not move.
    pub companions: Vec<String>,
}

/// Finds the folder the user means, whether it exists or not.
///
/// Windows accepts "été" for a folder named "Été". The index must keep the real
/// name, or the next scan would find the photos in another folder.
pub fn find_folder(location: &Location, wanted: &RelativePath) -> Result<Folder, MoveError> {
    let mut names = wanted.segments().filter(|name| !name.is_empty()).peekable();
    let mut existing = location.root().to_owned();
    while let Some(name) = names.peek() {
        let next = existing.join(name);
        match fs::symlink_metadata(&next) {
            Ok(metadata) if metadata.is_dir() => existing = next,
            // A file, or a link that could lead out of the library.
            Ok(_) => return Err(MoveError::ForbiddenFolder((*name).to_owned())),
            Err(error) if is_absence(&error) => break,
            Err(error) => return Err(error.into()),
        }
        names.next();
    }

    let real = existing.canonicalize()?;
    let forbidden = || MoveError::ForbiddenFolder(wanted.to_string());
    // Photos in the application's own data would be ignored by the scan.
    if real.starts_with(location.data_dir()) {
        return Err(forbidden());
    }
    let mut path = real
        .strip_prefix(location.root())
        .ok()
        .and_then(RelativePath::new)
        .ok_or_else(forbidden)?;

    let is_new = names.peek().is_some();
    for name in names {
        path = path
            .child(name)
            .filter(|_| is_portable_name(name))
            .ok_or_else(|| MoveError::InvalidName(name.to_owned()))?;
    }
    if path.segments().any(is_system_folder) {
        return Err(forbidden());
    }
    Ok(Folder { path, is_new })
}

/// Folders directly inside this one, even without photos.
pub fn subfolders(location: &Location, folder: &RelativePath) -> io::Result<Vec<RelativePath>> {
    let subfolders = originals::subfolders(&folder.under(location.root()))?;
    Ok(subfolders
        .iter()
        .filter(|path| *path != location.data_dir())
        .filter_map(|path| folder.child(path.file_name()?.to_str()?))
        .collect())
}

/// Tells what would happen to each photo. Only the move itself is certain:
/// another program may change the folders meanwhile.
pub fn forecast(
    location: &Location,
    folder: &Folder,
    photos: &[&RelativePath],
) -> io::Result<Vec<Forecast>> {
    let names_in = |folder: &str| -> io::Result<Vec<String>> {
        originals::entry_names(&location.root().join(folder))
    };
    let mut taken = HashSet::new();
    if !folder.is_new {
        taken.extend(names_in(folder.path.as_str())?.iter().map(|name| key(name)));
    }

    // Each folder is listed once, however many of its photos are moved.
    let mut companions_by_folder = HashMap::new();
    for photo in photos {
        if !companions_by_folder.contains_key(photo.folder()) {
            let mut companions: HashMap<String, Vec<String>> = HashMap::new();
            for name in names_in(photo.folder())? {
                if let Some(key) = companion_key(&name) {
                    companions.entry(key).or_default().push(name);
                }
            }
            companions_by_folder.insert(photo.folder(), companions);
        }
    }

    Ok(photos
        .iter()
        .map(|photo| {
            let mut forecast = Forecast::default();
            if photo.folder() == folder.path.as_str() {
                forecast.problem = Some(MoveError::AlreadyThere);
                return forecast;
            }
            // "insert" returns false if the name was already in the set, taken by
            // a file of the folder or by another photo of the same move.
            if !taken.insert(key(photo.file_name())) {
                forecast.problem = Some(MoveError::NameTaken);
                forecast.free_name = free_name(photo.file_name(), &mut taken);
            }
            let companions = &companions_by_folder[photo.folder()];
            forecast.companions = photo_keys(photo.file_name())
                .iter()
                .filter_map(|key| companions.get(key))
                .flatten()
                .cloned()
                .collect();
            forecast
        })
        .collect())
}

/// Finds a name for the photo, and reserves it.
fn free_name(name: &str, taken: &mut HashSet<String>) -> Option<String> {
    let free = (2..1000)
        .map(|number| numbered_name(name, number))
        .find(|name| !taken.contains(&key(name)))
        .filter(|name| is_portable_name(name))?;
    taken.insert(key(&free));
    Some(free)
}

/// For Windows, two names that only differ by their case are the same.
fn key(name: &str) -> String {
    if cfg!(windows) {
        name.to_lowercase()
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use photo_core::inventory::JOURNAL_FOLDER;

    use super::*;
    use crate::test_support::TestFolder;

    fn path(text: &str) -> RelativePath {
        RelativePath::new(Path::new(text)).unwrap()
    }

    /// A library that contains the application's own data.
    fn library(files: &[&str]) -> (TestFolder, Location) {
        let folder = TestFolder::new();
        for file in files.iter().chain(&["data/index.sqlite"]) {
            folder.write(file, b"content");
        }
        let location = Location::new(folder.path(), &folder.path().join("data")).unwrap();
        (folder, location)
    }

    #[test]
    fn folders_are_found_or_announced_as_new() {
        let (_folder, location) = library(&["Été/plage/a.jpg"]);
        let find = |wanted: &str| find_folder(&location, &path(wanted)).unwrap();
        let folder = |text: &str, is_new| Folder {
            path: path(text),
            is_new,
        };
        assert_eq!(find(""), folder("", false));
        assert_eq!(find("Été/plage"), folder("Été/plage", false));
        assert_eq!(find("Été/Noël/2020"), folder("Été/Noël/2020", true));
        assert!(!location.root().join("Été/Noël").exists());
        if cfg!(windows) {
            assert_eq!(find("été/PLAGE/x"), folder("Été/plage/x", true));
        }
    }

    #[test]
    fn folders_the_scan_ignores_are_refused() {
        let (folder, location) = library(&["a.jpg", ".photo-journal/journal.sqlite"]);
        let outside = TestFolder::new();
        folder.link_folder("link", outside.path());
        for wanted in [
            "data",
            "data/x",
            "link",
            "link/x",
            "a.jpg",
            JOURNAL_FOLDER,
            "x/.Trash-1000",
        ] {
            let result = find_folder(&location, &path(wanted));
            assert!(
                matches!(result, Err(MoveError::ForbiddenFolder(_))),
                "{wanted}: {result:?}"
            );
        }
        let result = find_folder(&location, &path("x/what?"));
        assert!(matches!(result, Err(MoveError::InvalidName(_))));
        assert_eq!(subfolders(&location, &path("")).unwrap(), []);
    }

    #[test]
    fn photos_that_would_collide_get_different_names() {
        let (_folder, location) =
            library(&["x/a.jpg", "y/a.jpg", "z/b.jpg", "to/a.jpg", "to/a (2).jpg"]);
        let folder = find_folder(&location, &path("to")).unwrap();
        let photos = [
            &path("x/a.jpg"),
            &path("y/a.jpg"),
            &path("z/b.jpg"),
            &path("to/a.jpg"),
        ];
        let forecasts = forecast(&location, &folder, &photos).unwrap();
        let names: Vec<_> = forecasts
            .iter()
            .map(|forecast| forecast.free_name.as_deref())
            .collect();
        assert_eq!(names, [Some("a (3).jpg"), Some("a (4).jpg"), None, None]);
        assert!(forecasts[2].problem.is_none());
        assert!(matches!(
            forecasts[3].problem,
            Some(MoveError::AlreadyThere)
        ));
    }
}
