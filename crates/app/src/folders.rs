//! Where the application keeps its own files: the index and the thumbnails in
//! `data`, the faces and their names in `visages`, and what the user installs in
//! `models` and `ffmpeg`.
//!
//! This never depends on the folder the application is started from: opened with
//! a double click, it would not find what it knows and would start all over again.

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Of the folder made for the application among those of the user.
const NAME: &str = "photo-app";

#[derive(Debug, thiserror::Error)]
#[error("impossible de savoir où ranger les données : la variable {0} n'est pas définie")]
pub struct UnknownFolder(&'static str);

/// Index, thumbnails and phones, which can be made again.
pub fn data() -> Result<PathBuf, UnknownFolder> {
    match env::var_os("PHOTO_DATA_DIR") {
        Some(chosen) => Ok(chosen.into()),
        None => Ok(base()?.join("data")),
    }
}

/// Faces and names: apart from the data that a scan can rebuild, which the user
/// may delete without a second thought. A copy that runs with its own data must
/// not touch the names of the one in use.
pub fn faces() -> Result<PathBuf, UnknownFolder> {
    match env::var_os("PHOTO_DATA_DIR") {
        Some(chosen) => Ok(Path::new(&chosen).join("visages")),
        None => Ok(base()?.join("visages")),
    }
}

pub fn models() -> Result<PathBuf, UnknownFolder> {
    Ok(base()?.join("models"))
}

pub fn ffmpeg() -> Result<PathBuf, UnknownFolder> {
    match env::var_os("PHOTO_FFMPEG_DIR") {
        Some(chosen) => Ok(chosen.into()),
        None => Ok(base()?.join("ffmpeg")),
    }
}

/// `cargo run` keeps its files in the project, so that what is tried during
/// development stays apart from what the released version knows.
fn base() -> Result<PathBuf, UnknownFolder> {
    if cfg!(debug_assertions) {
        // This crate is two folders down.
        let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        // Without the "..", for the messages.
        let project = std::path::absolute(&project).unwrap_or(project);
        Ok(project.join(".local"))
    } else {
        user_folder(|name| env::var_os(name))
    }
}

/// Where the system wants the data of the user's applications.
fn user_folder(variable: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf, UnknownFolder> {
    // An empty or relative path would again depend on where the application was
    // started.
    let folder = |name| {
        variable(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let all = if cfg!(windows) {
        folder("LOCALAPPDATA").ok_or(UnknownFolder("LOCALAPPDATA"))?
    } else {
        folder("XDG_DATA_HOME")
            .or_else(|| Some(folder("HOME")?.join(".local/share")))
            .ok_or(UnknownFolder("HOME"))?
    };
    Ok(all.join(NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the system answers for these variables, and nothing for the others.
    fn among(variables: &[(&str, &str)]) -> Result<PathBuf, UnknownFolder> {
        user_folder(|name| {
            let known = variables.iter().find(|(known, _)| *known == name);
            known.map(|(_, value)| value.into())
        })
    }

    #[test]
    #[cfg(windows)]
    fn on_windows_files_are_in_the_local_data_of_the_user() {
        let folder = among(&[("LOCALAPPDATA", r"C:\Users\lea\AppData\Local")]).unwrap();
        assert_eq!(folder, Path::new(r"C:\Users\lea\AppData\Local\photo-app"));
        for wrong in ["", "data"] {
            assert!(among(&[("LOCALAPPDATA", wrong)]).is_err());
        }
    }

    #[test]
    #[cfg(not(windows))]
    fn on_linux_files_are_in_the_data_folder_of_the_user() {
        let home = ("HOME", "/home/lea");
        let usual = Path::new("/home/lea/.local/share/photo-app");
        assert_eq!(among(&[home]).unwrap(), usual);
        assert_eq!(among(&[home, ("XDG_DATA_HOME", "data")]).unwrap(), usual);
        let chosen = among(&[home, ("XDG_DATA_HOME", "/data")]).unwrap();
        assert_eq!(chosen, Path::new("/data/photo-app"));
        assert!(among(&[]).is_err());
    }

    /// Tests are built like `cargo run`.
    #[test]
    fn during_development_files_stay_in_the_project() {
        let models = models().unwrap();
        assert!(models.is_absolute());
        let project = models.ancestors().nth(2).unwrap();
        assert!(project.join("Cargo.lock").is_file(), "{models:?}");
    }
}
