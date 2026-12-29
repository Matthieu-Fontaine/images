//! The only code that adds files to the library. A copy gets its name once it is
//! complete and has been read again: under its final name, it is always whole.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use photo_core::inventory::JOURNAL_FOLDER;
use photo_core::relative_path::RelativePath;

use super::analysis::{SourceFile, hash_file};
use super::source::Source;
use crate::arrange::files::{MissingFolder, MoveError, prepare_folder, rename, sync_folders};
use crate::originals::IssueReason;

/// Where every copy is written before it gets its name: in the journal's folder,
/// so on the same disk, and never taken for a photo by a scan.
const DRAFT: &str = "import.part";

/// Why a file was not copied. Its source is intact in every case.
#[derive(Debug, thiserror::Error)]
pub enum CopyError {
    #[error("importation arrêtée")]
    Stopped,
    #[error("modifié depuis l'analyse")]
    Changed,
    #[error(transparent)]
    Source(IssueReason),
    #[error("écriture impossible dans la bibliothèque ({0})")]
    Draft(io::Error),
    #[error("la copie, relue, est différente de l'original")]
    Different,
    #[error(transparent)]
    Place(#[from] MoveError),
}

impl CopyError {
    /// The following files would fail too.
    pub fn is_disk_full(&self) -> bool {
        let (Self::Draft(error) | Self::Place(MoveError::Failed(error))) = self else {
            return false;
        };
        matches!(
            error.kind(),
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded
        )
    }
}

impl From<IssueReason> for CopyError {
    fn from(reason: IssueReason) -> Self {
        match reason {
            IssueReason::ChangedSinceScan => Self::Changed,
            reason => Self::Source(reason),
        }
    }
}

/// Copies one file into the library, with its date. Never overwrites anything:
/// on error, nothing has appeared at `destination`.
///
/// Calls `each` with the length of every block, read twice: from the source,
/// then from the copy.
pub fn copy(
    root: &Path,
    source: &dyn Source,
    file: &SourceFile,
    destination: &RelativePath,
    stop: &AtomicBool,
    each: &mut dyn FnMut(u64),
) -> Result<(), CopyError> {
    // What is copied is what the analysis saw.
    source.check_unchanged(&file.path, file.stamp)?;
    let hash = write_draft(root, source, file, stop, each)?;
    source.remember(&file.path, file.stamp, &hash);
    // The system may answer from its memory rather than from the disk: this
    // finds a faulty copy, not every faulty disk.
    match hash_file(root, &draft_path(), stop, each).map_err(CopyError::Source)? {
        None => return Err(CopyError::Stopped),
        Some(copied) if copied != hash => return Err(CopyError::Different),
        Some(_) => {}
    }

    prepare_folder(root, destination, MissingFolder::Create)?;
    let (from, to) = (native_draft(root), destination.under(root));
    rename(&from, &to)?;
    sync_folders(&from, &to);
    Ok(())
}

/// Copies the content and the date, and waits until the disk has them.
fn write_draft(
    root: &Path,
    source: &dyn Source,
    file: &SourceFile,
    stop: &AtomicBool,
    each: &mut dyn FnMut(u64),
) -> Result<blake3::Hash, CopyError> {
    let mut draft = create_draft(root).map_err(CopyError::Draft)?;
    let mut hasher = blake3::Hasher::new();
    let mut failure = None;
    let end = source.read_blocks(&file.path, &mut |block| {
        if stop.load(Ordering::Relaxed) {
            return ControlFlow::Break(());
        }
        if let Err(error) = draft.write_all(block) {
            failure = Some(error);
            return ControlFlow::Break(());
        }
        hasher.update(block);
        each(block.len() as u64);
        ControlFlow::Continue(())
    })?;
    if let Some(error) = failure {
        return Err(CopyError::Draft(error));
    }
    if end.is_break() {
        return Err(CopyError::Stopped);
    }
    // The date of the file is that of the photo when nothing else gives it.
    set_date(&draft, file)
        .and_then(|()| draft.sync_all())
        .map_err(CopyError::Draft)?;
    Ok(hasher.finalize())
}

/// Forgets a copy left unfinished, which can weigh gigabytes. The file itself
/// stays, empty: the application deletes nothing in the library.
pub fn empty_draft(root: &Path) -> io::Result<()> {
    match fs::symlink_metadata(native_draft(root)) {
        Ok(metadata) if metadata.len() > 0 => create_draft(root).map(|_| ()),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "writes a copy aside, in the application's own folder"
)]
fn create_draft(root: &Path) -> io::Result<File> {
    let path = native_draft(root);
    // A link would empty the file it leads to.
    if fs::symlink_metadata(&path).is_ok_and(|metadata| !metadata.is_file()) {
        return Err(io::Error::other(format!("{DRAFT} n'est pas un fichier")));
    }
    File::create(path)
}

#[expect(
    clippy::disallowed_methods,
    reason = "gives a copy the date of its original"
)]
fn set_date(draft: &File, file: &SourceFile) -> io::Result<()> {
    draft.set_modified(file.stamp.modified())
}

fn native_draft(root: &Path) -> PathBuf {
    draft_path().under(root)
}

fn draft_path() -> RelativePath {
    RelativePath::default()
        .portable_child(JOURNAL_FOLDER)
        .portable_child(DRAFT)
}
