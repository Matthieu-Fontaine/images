//! Moves photos inside the library, only when the user asks for it.
//!
//! The intent is written in the journal before touching any file, and each
//! result just after. Whatever the moment of an interruption, the journal says
//! which photos were concerned, and the disk where they are.

mod destination;
pub mod files;
mod history;
pub mod journal;

use std::io;
use std::path::Path;

use photo_core::inventory::FileStamp;
use photo_core::recovery::{Conclusion, conclude};
use photo_core::relative_path::RelativePath;

use crate::originals;
use journal::{Journal, Plan, Settlement};

pub use destination::{Folder, Forecast, find_folder, forecast, subfolders};
pub use files::MoveError;
pub use history::{Entry, History, ImportedFile, Operation, PastImport, Undoable};
pub use journal::JournalError;

/// A photo, and where the user wants it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relocation {
    pub source: RelativePath,
    pub destination: RelativePath,
    /// As the index knows the photo: what moves must be what the user saw.
    pub stamp: FileStamp,
}

/// The operation stopped. Photos already moved stay so, and the others are where
/// they were: [`recover`] tells which.
#[derive(Debug, thiserror::Error)]
pub enum ArrangeError {
    #[error("la bibliothèque est inaccessible ({0})")]
    Unreachable(io::Error),
    #[error(transparent)]
    Journal(#[from] JournalError),
}

/// What an interruption had left unknown.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Recovery {
    pub moved: usize,
    pub not_moved: usize,
    /// The photo is at neither place.
    pub uncertain: usize,
    /// Could not be checked for now: tried again next time.
    pub unverified: usize,
}

/// What an operation did.
#[derive(Debug, Default)]
pub struct Report {
    /// In the journal. `None` if there was nothing to do.
    pub operation: Option<i64>,
    /// One for each photo, in the order of the request.
    pub results: Vec<Result<(), MoveError>>,
}

/// Moves each photo, or says why it stayed. One refusal does not stop the others.
pub fn move_photos(root: &Path, relocations: &[Relocation]) -> Result<Report, ArrangeError> {
    run(root, relocations.iter().collect(), |journal| {
        journal.plan(relocations)
    })
}

/// Brings photos back, exactly as if the user moved them the other way: nothing
/// is overwritten, and it is written in the journal. Each move comes with the
/// one it reverses, see [`History::undoable`].
pub fn undo(
    root: &Path,
    operation: i64,
    moves: &[(i64, Relocation)],
) -> Result<Report, ArrangeError> {
    let relocations = moves.iter().map(|(_, relocation)| relocation).collect();
    run(root, relocations, |journal| {
        journal.plan_undo(operation, moves)
    })
}

fn run(
    root: &Path,
    relocations: Vec<&Relocation>,
    write_plan: impl FnOnce(&mut Journal) -> Result<Plan, JournalError>,
) -> Result<Report, ArrangeError> {
    originals::check_root(root).map_err(ArrangeError::Unreachable)?;
    if relocations.is_empty() {
        return Ok(Report::default());
    }
    let mut journal = Journal::open(root)?;
    settle_interrupted(root, &journal)?;

    let plan = write_plan(&mut journal)?;
    let results = plan
        .ids
        .into_iter()
        .zip(relocations)
        .map(|(id, relocation)| carry_out(root, &journal, id, relocation))
        .collect::<Result<_, _>>()?;
    Ok(Report {
        operation: Some(plan.operation),
        results,
    })
}

fn carry_out(
    root: &Path,
    journal: &Journal,
    id: i64,
    relocation: &Relocation,
) -> Result<Result<(), MoveError>, ArrangeError> {
    let result = files::relocate(root, relocation);
    let settlement = match &result {
        Ok(()) => Settlement::Moved,
        Err(error) => {
            // An unplugged disk is not a refusal: leave the rest undecided.
            originals::check_root(root).map_err(ArrangeError::Unreachable)?;
            Settlement::Refused {
                reason: error.to_string(),
            }
        }
    };
    journal.settle(id, &settlement)?;
    Ok(result)
}

/// Finds out what became of the moves an interruption left without a result.
/// Only the journal is updated: no file is moved.
pub fn recover(root: &Path) -> Result<Recovery, ArrangeError> {
    originals::check_root(root).map_err(ArrangeError::Unreachable)?;
    match Journal::open_existing(root)? {
        Some(journal) => settle_interrupted(root, &journal),
        None => Ok(Recovery::default()),
    }
}

fn settle_interrupted(root: &Path, journal: &Journal) -> Result<Recovery, ArrangeError> {
    let mut recovery = Recovery::default();
    for planned in journal.planned()? {
        let Relocation {
            source,
            destination,
            stamp,
        } = &planned.relocation;
        let places = files::is_at(root, source, *stamp)
            .and_then(|at_source| Ok((at_source, files::is_at(root, destination, *stamp)?)));
        let Ok((at_source, at_destination)) = places else {
            recovery.unverified += 1;
            continue;
        };
        let settlement = match conclude(at_source, at_destination) {
            Conclusion::Moved => {
                recovery.moved += 1;
                Settlement::Moved
            }
            Conclusion::NotMoved => {
                recovery.not_moved += 1;
                Settlement::Refused {
                    reason: "opération interrompue avant ce déplacement".to_owned(),
                }
            }
            Conclusion::Uncertain => {
                // The disk may have been unplugged since the last check.
                originals::check_root(root).map_err(ArrangeError::Unreachable)?;
                recovery.uncertain += 1;
                Settlement::Uncertain
            }
        };
        journal.settle(planned.id, &settlement)?;
    }
    Ok(recovery)
}

#[cfg(test)]
mod tests;
