//! Goes through photos to learn something from their pixels. Nothing here is
//! about faces: any other recognition can use it.

use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;

use image::RgbImage;
use photo_core::media_kind::MediaKind;
use photo_core::relative_path::RelativePath;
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

/// How many photos to work on at once: every core but one, so that the computer
/// stays pleasant to use. Each needs the memory of one whole photo.
pub fn ordinary_workers() -> usize {
    thread::available_parallelism().map_or(1, |cores| cores.get().saturating_sub(1).max(1))
}

/// Reads each of these photos once, named by its content, `workers` at a time.
///
/// `learn` works on the pixels, and only concerns one photo: if it fails, even
/// by a panic, the others go on. `save` is called from this thread alone. It
/// keeps the answer at once, so that an interruption loses nothing; if it fails,
/// everything stops. Answers come in the order in which they are ready.
///
/// The library is not reserved: only what the index says at the moment of
/// reading each photo is used, so photos may be moved meanwhile.
#[expect(
    clippy::too_many_arguments,
    reason = "each is used once, by one caller"
)]
pub fn run<T: Send, E>(
    store: &Store,
    location: &Location,
    photos: &[blake3::Hash],
    workers: usize,
    stop: &AtomicBool,
    learn: impl Fn(&RgbImage) -> Result<T, String> + Sync,
    mut save: impl FnMut(&blake3::Hash, T) -> Result<(), E>,
    progress: &mut dyn FnMut(usize),
) -> Result<Run, RunError<E>> {
    let mut run = Run::default();
    let mut photos = photos.iter();
    let mut finished = 0;
    // Given one by one to whichever thread is free.
    let (jobs, waiting) = mpsc::channel::<(blake3::Hash, RelativePath)>();
    let waiting = Mutex::new(waiting);
    let (answers, answered) = mpsc::channel();
    let work = |answers: mpsc::Sender<_>| {
        loop {
            // The lock is released before the work starts.
            let job = waiting
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv();
            // No more photos, or an error has ended the run.
            let Ok((hash, path)) = job else { break };
            // Whatever happens, an answer must be sent: it is waited for.
            let answer =
                panic::catch_unwind(AssertUnwindSafe(|| learn(&pixels(location, &path, &hash)?)))
                    .unwrap_or_else(|_| Err("erreur interne pendant l'analyse".to_owned()));
            if answers.send((hash, path, answer)).is_err() {
                break;
            }
        }
    };
    thread::scope(|scope| {
        // Moved here, so that leaving, even on an error, tells the threads to end.
        let jobs = jobs;
        for _ in 0..workers.max(1) {
            let answers = answers.clone();
            scope.spawn(|| work(answers));
        }
        let mut under_way = 0;
        loop {
            while under_way < workers.max(1) && !run.stopped {
                if photos.len() > 0 && stop.load(Ordering::Relaxed) {
                    run.stopped = true;
                    break;
                }
                let Some(hash) = photos.next() else { break };
                // Absent if the photo has been removed or edited since the list
                // was made: the scan that saw it knows what to say.
                match store.place_of(location.root_name(), MediaKind::Photo, hash)? {
                    Some(place) => {
                        // Cannot fail: the other end lives as long as this one.
                        let _ = jobs.send((*hash, place.path));
                        under_way += 1;
                    }
                    None => {
                        finished += 1;
                        progress(finished);
                    }
                }
            }
            // Those already started are finished, even after a stop.
            if under_way == 0 {
                return Ok(run);
            }
            let Ok((hash, path, answer)) = answered.recv() else {
                return Ok(run);
            };
            under_way -= 1;
            match answer {
                Ok(answer) => save(&hash, answer).map_err(RunError::Save)?,
                Err(reason) => {
                    // One bad file is normal; an unplugged disk must stop all.
                    location.check()?;
                    run.skipped.push(Skipped {
                        path: path.as_str().to_owned(),
                        reason,
                    });
                }
            }
            finished += 1;
            progress(finished);
        }
    })
}

fn pixels(
    location: &Location,
    path: &RelativePath,
    hash: &blake3::Hash,
) -> Result<RgbImage, String> {
    // Otherwise the answer would be kept under the name of another content.
    let content = originals::read_expected(location.root(), path, hash)
        .map_err(|reason| reason.to_string())?;
    media::upright_pixels(&content).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    use super::*;
    use crate::scan::tests::Fixture;
    use crate::test_support::TestPhoto;

    /// Photos 1 to `count` pixels wide.
    fn library(count: u32) -> (Fixture, Vec<blake3::Hash>) {
        let mut fixture = Fixture::new(&[]);
        for width in 1..=count {
            let photo = TestPhoto::new(width, 10).jpeg();
            fixture.library.write(&format!("{width}.jpg"), &photo);
        }
        fixture.scan();
        let location = fixture.location();
        let photos = fixture.store.photo_contents(location.root_name()).unwrap();
        (fixture, photos)
    }

    #[test]
    fn several_photos_are_read_at_once_and_each_is_saved_once() {
        let (fixture, photos) = library(12);
        let (now, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let (mut saved, mut steps) = (Vec::new(), Vec::new());
        let run = run(
            &fixture.store,
            &fixture.location(),
            &photos,
            4,
            &AtomicBool::new(false),
            |photo| {
                most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(20));
                now.fetch_sub(1, Ordering::SeqCst);
                match photo.width() {
                    3 => Err("refused".to_owned()),
                    5 => panic!("a bug in the model"),
                    width => Ok(width),
                }
            },
            |photo, width| -> Result<(), String> {
                saved.push((*photo, width));
                Ok(())
            },
            &mut |finished| steps.push(finished),
        )
        .unwrap();
        assert!((2..=4).contains(&most.into_inner()));
        assert_eq!(steps, (1..=12).collect::<Vec<_>>());
        assert_eq!(run.skipped.len(), 2);
        assert!(!run.stopped);
        assert_eq!(saved.len(), 10);
        // Each answer goes with its own photo.
        let widths: HashSet<_> = saved.iter().map(|(_, width)| *width).collect();
        assert_eq!(widths.len(), 10);
        for (photo, width) in saved {
            let expected = TestPhoto::new(width, 10).jpeg();
            assert_eq!(photo, blake3::hash(&expected));
        }
    }

    #[test]
    fn what_is_under_way_when_the_user_stops_is_kept() {
        let (fixture, photos) = library(12);
        let stop = AtomicBool::new(false);
        let mut saved = 0;
        let run = run(
            &fixture.store,
            &fixture.location(),
            &photos,
            4,
            &stop,
            |_| Ok(()),
            |_, ()| -> Result<(), String> {
                saved += 1;
                stop.store(true, Ordering::Relaxed);
                Ok(())
            },
            &mut |_| {},
        )
        .unwrap();
        assert!(run.stopped);
        assert_eq!(saved, 4);
    }

    #[test]
    fn an_answer_that_cannot_be_saved_ends_everything() {
        let (fixture, photos) = library(12);
        let result = run(
            &fixture.store,
            &fixture.location(),
            &photos,
            4,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, ()| Err("disk full"),
            &mut |_| {},
        );
        assert!(matches!(result, Err(RunError::Save("disk full"))));
    }
}
