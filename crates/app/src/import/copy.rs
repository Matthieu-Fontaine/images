//! Copies what the analysis found new, once the user has confirmed.
//!
//! The intent is written in the journal before copying anything, and each result
//! just after. There is nothing to resume after an interruption: a new analysis
//! finds the files already copied in the library.

use std::collections::HashSet;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use photo_core::import::{destinations, is_copy};
use photo_core::media_kind::MediaKind;
use photo_core::portable_name::numbered_name;
use photo_core::relative_path::RelativePath;
use serde::Serialize;

use super::analysis::{CurrentFile, SourceFile, SourceProblem};
use super::files::{self, CopyError};
use super::source::Source;
use super::sources::Sources;
use crate::arrange::files::stamp_of;
use crate::arrange::journal::{Journal, JournalError, PlannedCopy};
use crate::originals;

/// The import stopped, and the library cannot say how far it got for now. Files
/// already copied are whole; [`recover`] completes the journal later.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("la bibliothèque est inaccessible ({0})")]
    Unreachable(io::Error),
    #[error(transparent)]
    Journal(#[from] JournalError),
}

/// How far the copy has got.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CopyProgress {
    /// Where the files arrive, from the root. Absent until the first file.
    pub folder: Option<String>,
    pub finished: usize,
    pub total: usize,
    /// A block counts for half once copied, and entirely once read again.
    pub bytes_done: u64,
    pub bytes_total: u64,
    /// Absent until the first file.
    pub file: Option<CurrentFile>,
    /// This file is being read again, to compare it with its original.
    pub checking: bool,
}

/// What an import did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    /// Created in the library, if at least one file was copied.
    pub folder: String,
    pub photos: usize,
    pub videos: usize,
    /// Files that could not be copied, and why.
    pub refused: Vec<SourceProblem>,
    /// Files not tried, because the import stopped before.
    pub remaining: usize,
    /// Why it stopped before the end.
    pub stopped: Option<String>,
}

/// Copies these files. One refusal does not stop the others; a full disk, a
/// source unplugged or `stop` does.
pub fn copy_all(
    root: &Path,
    sources: &Sources,
    new: &[SourceFile],
    stop: &AtomicBool,
    progress: &mut dyn FnMut(CopyProgress),
) -> Result<Report, ImportError> {
    originals::check_root(root).map_err(ImportError::Unreachable)?;
    // Held until the end: no other instance can import at the same time.
    let mut journal = Journal::open(root)?;
    settle_interrupted(root, &journal)?;

    let folder = free_folder(root, &journal.import_folder_name()?)?;
    let copies = plan(&folder, sources, new);
    let plan = journal.plan_import(&folder, &copies)?;

    let mut report = Report {
        folder: folder.to_string(),
        ..Report::default()
    };
    let bytes_total: u64 = new.iter().map(|file| file.stamp.size).sum();
    let mut bytes_before = 0;
    for (index, ((file, copy), id)) in new.iter().zip(&copies).zip(plan.ids).enumerate() {
        let source = sources.get(file.source);
        let size = file.stamp.size;
        let current = |bytes_done| CurrentFile {
            path: file.path.to_string(),
            bytes_done,
            bytes_total: size,
        };
        let mut bytes_read = 0;
        let result = if stop.load(Ordering::Relaxed) {
            Err(CopyError::Stopped)
        } else {
            files::copy(root, source, file, &copy.destination, stop, &mut |length| {
                bytes_read += length;
                let checking = bytes_read > size;
                progress(CopyProgress {
                    folder: Some(folder.to_string()),
                    finished: index,
                    total: new.len(),
                    bytes_done: bytes_before + bytes_read / 2,
                    bytes_total,
                    file: Some(current(if checking {
                        bytes_read - size
                    } else {
                        bytes_read
                    })),
                    checking,
                });
            })
        };
        match result {
            Ok(()) => {
                journal.settle_copy(id, Ok(()))?;
                match file.kind {
                    MediaKind::Photo => report.photos += 1,
                    MediaKind::Video => report.videos += 1,
                }
            }
            Err(error) => {
                // A phone gives up what it was doing when asked to stop, which
                // must not look like a failure.
                let error = if stop.load(Ordering::Relaxed) {
                    CopyError::Stopped
                } else {
                    error
                };
                // Without the library, nothing can be written, even in the journal.
                originals::check_root(root).map_err(ImportError::Unreachable)?;
                if let Some(reason) = reason_to_stop(&error, source) {
                    journal.settle_remaining_copies(plan.import, &reason)?;
                    report.remaining = new.len() - index;
                    report.stopped = Some(reason);
                    break;
                }
                let reason = error.to_string();
                journal.settle_copy(id, Err(&reason))?;
                report.refused.push(SourceProblem {
                    path: copy.source.clone(),
                    reason,
                });
            }
        }
        // Exact again, even if the file could not be copied to its end.
        bytes_before += file.stamp.size;
        progress(CopyProgress {
            folder: Some(folder.to_string()),
            finished: index + 1,
            total: new.len(),
            bytes_done: bytes_before,
            bytes_total,
            file: Some(current(size)),
            checking: true,
        });
    }
    // Only space is at stake, and the next import or scan tries again.
    let _ = files::empty_draft(root);
    Ok(report)
}

/// `None` if only this file is concerned.
fn reason_to_stop(error: &CopyError, source: &dyn Source) -> Option<String> {
    if matches!(error, CopyError::Stopped) {
        Some(error.to_string())
    } else if error.is_disk_full() {
        Some("le disque de la bibliothèque est plein".to_owned())
    } else {
        let lost = source.check().err()?;
        Some(format!(
            "{} est devenu inaccessible ({lost})",
            source.described()
        ))
    }
}

fn plan(folder: &RelativePath, sources: &Sources, new: &[SourceFile]) -> Vec<PlannedCopy> {
    let files: Vec<_> = new.iter().map(|file| (file.source, &file.path)).collect();
    let names = sources.names();
    let folder = match names.as_slice() {
        [name] if sources.get(0).always_named() => folder.portable_child(name),
        _ => folder.clone(),
    };
    destinations(&folder, &names, &files)
        .into_iter()
        .zip(new)
        .map(|(destination, file)| PlannedCopy {
            source: sources.get(file.source).shown_file(file.path.as_str()),
            destination,
            stamp: file.stamp,
        })
        .collect()
}

/// A folder that does not exist yet: two imports can start in the same minute.
fn free_folder(root: &Path, name: &str) -> Result<RelativePath, ImportError> {
    let taken: HashSet<_> = originals::entry_names(root)
        .map_err(ImportError::Unreachable)?
        .iter()
        .map(|name| name.to_lowercase())
        .collect();
    let mut free = name.to_owned();
    let mut number = 2;
    while taken.contains(&free.to_lowercase()) {
        free = numbered_name(name, number);
        number += 1;
    }
    Ok(RelativePath::default().portable_child(&free))
}

/// Completes the journal after an interruption, and forgets the copy that was
/// being written. No photo is touched.
pub fn recover(root: &Path) -> Result<(), ImportError> {
    originals::check_root(root).map_err(ImportError::Unreachable)?;
    let Some(journal) = Journal::open_existing(root)? else {
        return Ok(());
    };
    settle_interrupted(root, &journal)?;
    files::empty_draft(root).map_err(ImportError::Unreachable)
}

fn settle_interrupted(root: &Path, journal: &Journal) -> Result<(), ImportError> {
    for (id, copy) in journal.planned_copies()? {
        // An error means that it could not be checked: tried again next time.
        let Ok(found) = stamp_of(&copy.destination.under(root)) else {
            continue;
        };
        // A copy only gets its name once complete, so being there is enough.
        let result = if found.is_some_and(|found| is_copy(copy.stamp, found)) {
            Ok(())
        } else {
            // The disk may have been unplugged since the last check.
            originals::check_root(root).map_err(ImportError::Unreachable)?;
            Err("importation interrompue avant cette copie")
        };
        journal.settle_copy(id, result)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
