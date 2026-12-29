//! Brings into the library the photos and videos of other places.
//!
//! The analysis only reads. It says what is new, so that the user can decide.
//! The copy then adds files, and never changes nor replaces one.

mod analysis;
mod background;
mod copy;
mod files;
mod source;
mod sources;

pub use background::{Chosen, ImportStatus, Importer, NotStarted};
pub use copy::recover;
pub use source::Source;
pub use sources::{SourceError, Sources};
