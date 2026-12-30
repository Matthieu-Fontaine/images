//! Domain logic of the photo manager.
//!
//! This crate only works on values: it never opens a file, a database or a
//! socket. Those belong to `photo-app`, which depends on this crate and not the
//! other way round.

pub mod android;
pub mod byte_range;
pub mod capture_date;
pub mod companion;
pub mod display_path;
pub mod face;
pub mod face_grouping;
pub mod import;
pub mod inventory;
pub mod media_kind;
pub mod moves;
pub mod portable_name;
pub mod position;
pub mod recorded_date;
pub mod recovery;
pub mod relative_path;
