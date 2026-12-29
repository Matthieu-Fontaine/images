//! The only code allowed to move the user's files. It never copies, replaces or
//! deletes anything: a move is a single rename, done entirely or not at all.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use photo_core::inventory::{FileStamp, is_system_folder};
use photo_core::media_kind::MediaKind;
use photo_core::portable_name::is_portable_name;
use photo_core::relative_path::RelativePath;

use super::Relocation;

/// Why a photo or a video was left where it was.
#[derive(Debug, thiserror::Error)]
pub enum MoveError {
    #[error("ce n'est ni une photo ni une vidéo")]
    NotMedia,
    #[error("le fichier est déjà dans ce dossier")]
    AlreadyThere,
    #[error("le fichier n'est plus à cet endroit")]
    SourceMissing,
    #[error("le fichier a été modifié depuis le dernier scan")]
    Changed,
    #[error("un fichier porte déjà ce nom dans le dossier d'arrivée")]
    NameTaken,
    #[error("« {0} » n'est pas un nom valide sur Windows et Linux")]
    InvalidName(String),
    #[error("les fichiers ne peuvent pas être déplacés dans « {0} »")]
    ForbiddenFolder(String),
    #[error("le dossier d'arrivée est sur un autre disque")]
    OtherDisk,
    #[error("ce disque ne permet pas de déplacer sans risque d'écraser un fichier")]
    Unsupported,
    #[error("déplacement impossible ({0})")]
    Failed(#[from] io::Error),
}

/// Moves one photo or video inside the library. On error, it has not moved.
pub fn relocate(root: &Path, relocation: &Relocation) -> Result<(), MoveError> {
    let Relocation {
        source,
        destination,
        stamp,
    } = relocation;
    // Neither a stray document, nor a video that would become a photo.
    if kind_of(source).is_none() || kind_of(source) != kind_of(destination) {
        return Err(MoveError::NotMedia);
    }
    // A name that already exists is accepted as it is.
    if destination.file_name() != source.file_name() && !is_portable_name(destination.file_name()) {
        return Err(MoveError::InvalidName(destination.file_name().to_owned()));
    }

    // Moving is not renaming.
    if source.folder() == destination.folder() {
        return Err(MoveError::AlreadyThere);
    }

    // The source first, so that a refused photo leaves no new folder behind.
    prepare_folder(root, source, MissingFolder::Refuse)?;
    match stamp_of(&source.under(root))? {
        None => return Err(MoveError::SourceMissing),
        Some(current) if current != *stamp => return Err(MoveError::Changed),
        Some(_) => {}
    }
    prepare_folder(root, destination, MissingFolder::Create)?;

    let (from, to) = (source.under(root), destination.under(root));
    rename(&from, &to)?;
    sync_folders(&from, &to);
    Ok(())
}

/// Whether the photo, recognised by its size and date, is at this place. An
/// error means that it could not be checked, not that it is absent.
pub fn is_at(root: &Path, path: &RelativePath, stamp: FileStamp) -> io::Result<bool> {
    Ok(stamp_of(&path.under(root))? == Some(stamp))
}

fn kind_of(path: &RelativePath) -> Option<MediaKind> {
    let extension = Path::new(path.file_name()).extension()?;
    MediaKind::from_extension(extension.to_str()?)
}

/// `None` if there is no ordinary file there. Links are not followed.
pub fn stamp_of(path: &Path) -> io::Result<Option<FileStamp>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => {
            Ok(Some(FileStamp::new(metadata.len(), metadata.modified()?)))
        }
        Ok(_) => Ok(None),
        Err(error) if is_absence(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

/// `NotADirectory`: a parent folder has been replaced by a file.
/// `InvalidFilename`: this system cannot even have such a name.
pub(super) fn is_absence(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::InvalidFilename
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MissingFolder {
    Refuse,
    Create,
}

/// Checks every folder that leads to `file`, one by one: a link among them could
/// lead out of the library.
pub fn prepare_folder(
    root: &Path,
    file: &RelativePath,
    missing: MissingFolder,
) -> Result<(), MoveError> {
    let mut folder: PathBuf = root.to_owned();
    for name in file.folder().split('/').filter(|name| !name.is_empty()) {
        if is_system_folder(name) {
            return Err(MoveError::ForbiddenFolder(name.to_owned()));
        }
        folder.push(name);
        match fs::symlink_metadata(&folder) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Err(MoveError::ForbiddenFolder(name.to_owned())),
            Err(error) if is_absence(&error) => match missing {
                MissingFolder::Refuse => return Err(MoveError::SourceMissing),
                MissingFolder::Create if !is_portable_name(name) => {
                    return Err(MoveError::InvalidName(name.to_owned()));
                }
                MissingFolder::Create => fs::create_dir(&folder)?,
            },
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

/// The system refuses an existing destination by itself: checking first would
/// leave another program the time to create the file in between.
#[expect(
    clippy::disallowed_methods,
    reason = "moves a file when the user asks for it, without overwriting"
)]
pub fn rename(from: &Path, to: &Path) -> Result<(), MoveError> {
    renamore::rename_exclusive(from, to).map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => MoveError::NameTaken,
        ErrorKind::CrossesDevices => MoveError::OtherDisk,
        ErrorKind::Unsupported => MoveError::Unsupported,
        _ => MoveError::Failed(error),
    })
}

/// Makes the move survive a power cut before the journal announces it.
///
/// Errors are ignored because the photo has moved whatever happens here. At
/// worst, after a power cut, the journal announces a move the disk has forgotten.
#[cfg(unix)]
pub fn sync_folders(from: &Path, to: &Path) {
    for folder in [to.parent(), from.parent()].into_iter().flatten() {
        let _ = fs::File::open(folder).and_then(|folder| folder.sync_all());
    }
}

/// Windows has no simple equivalent, but keeps its own journal of renames.
#[cfg(not(unix))]
pub fn sync_folders(_from: &Path, _to: &Path) {}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::test_support::TestFolder;

    /// Renaming cannot leave the disk, and nothing must be copied instead.
    #[test]
    fn another_disk_is_refused() {
        let library = TestFolder::new();
        library.write("a.jpg", b"a");
        // Always in memory, so never on the same disk as the temporary folder.
        let other = tempfile::tempdir_in("/dev/shm").unwrap();
        let destination = other.path().join("a.jpg");
        let result = rename(&library.path().join("a.jpg"), &destination);
        assert!(matches!(result, Err(MoveError::OtherDisk)), "{result:?}");
        assert!(library.path().join("a.jpg").exists() && !destination.exists());
    }
}
