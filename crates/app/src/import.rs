//! Brings into the library the photos and videos of other folders.
//!
//! The analysis only reads. It says what is new, so that the user can decide.

mod analysis;
mod background;
mod sources;

pub use background::{ImportStatus, Importer};
pub use sources::{SourceError, Sources};
