//! Goes through photos to learn something from their pixels. Nothing here is
//! about faces: any other recognition can use it.

use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};

use image::RgbImage;
use photo_core::media_kind::MediaKind;
use serde::Serialize;

use crate::media;
use crate::originals;
use crate::scan::{Location, ScanError};
use crate::store::{Store, StoreError};

/// A photo left for the next analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Skipped {
    /// Relative to the library root.
    pub path: String,
    pub reason: String,
}

/// How a run ended. What was learnt before a stop is kept by the caller.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub skipped: Vec<Skipped>,
    /// Stopped before the end, on request.
    pub stopped: bool,
}

/// Something that makes it useless to go on with the other photos.
#[derive(Debug, thiserror::Error)]
pub enum RunError<E> {
    #[error(transparent)]
    Library(#[from] ScanError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("{0}")]
    Save(E),
}

/// Reads each of these photos once, named by its content.
///
/// `learn` works on the pixels, and only concerns one photo: if it fails, even
/// by a panic, the others go on. `save` keeps the answer at once, so that an
/// interruption loses nothing; if it fails, everything stops.
///
/// The library is not reserved: only what the index says at the moment of
/// reading each photo is used, so photos may be moved meanwhile.
pub fn run<T, E>(
    store: &Store,
    location: &Location,
    photos: &[blake3::Hash],
    stop: &AtomicBool,
    learn: impl Fn(&RgbImage) -> Result<T, String>,
    mut save: impl FnMut(&blake3::Hash, T) -> Result<(), E>,
    progress: &mut dyn FnMut(usize),
) -> Result<Run, RunError<E>> {
    let mut run = Run::default();
    for (index, hash) in photos.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            run.stopped = true;
            break;
        }
        // Absent if the photo has been removed or edited since the list was
        // made: the scan that saw it knows what to say.
        if let Some(place) = store.place_of(location.root_name(), MediaKind::Photo, hash)? {
            let answer = pixels(location, &place.path, hash).and_then(|pixels| {
                panic::catch_unwind(AssertUnwindSafe(|| learn(&pixels)))
                    .unwrap_or_else(|_| Err("erreur interne pendant l'analyse".to_owned()))
            });
            match answer {
                Ok(answer) => save(hash, answer).map_err(RunError::Save)?,
                Err(reason) => {
                    // One bad file is normal; an unplugged disk must stop all.
                    location.check()?;
                    run.skipped.push(Skipped {
                        path: place.path.as_str().to_owned(),
                        reason,
                    });
                }
            }
        }
        progress(index + 1);
    }
    Ok(run)
}

fn pixels(
    location: &Location,
    path: &photo_core::relative_path::RelativePath,
    hash: &blake3::Hash,
) -> Result<RgbImage, String> {
    let content = originals::read(location.root(), path).map_err(|reason| reason.to_string())?;
    // Otherwise the answer would be kept under the name of another content.
    if blake3::hash(&content) != *hash {
        return Err(originals::IssueReason::ChangedSinceScan.to_string());
    }
    media::upright_pixels(&content).map_err(|error| error.to_string())
}
