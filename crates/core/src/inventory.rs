//! Rules of the inventory: what to skip, and what has changed.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// What tells us cheaply, without opening a file, that it has not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    pub size: u64,
    /// Nanoseconds since 1970, negative for older dates.
    pub modified_ns: i64,
}

impl FileStamp {
    pub fn new(size: u64, modified: SystemTime) -> Self {
        // An i64 covers the years 1677 to 2262. Absurd dates outside that range
        // are clamped rather than rejected: the photo itself is still valid.
        let modified_ns = match modified.duration_since(UNIX_EPOCH) {
            Ok(after) => i64::try_from(after.as_nanos()).unwrap_or(i64::MAX),
            Err(before) => {
                i64::try_from(before.duration().as_nanos()).map_or(i64::MIN, |nanos| -nanos)
            }
        };
        Self { size, modified_ns }
    }

    pub fn modified(self) -> SystemTime {
        let distance = Duration::from_nanos(self.modified_ns.unsigned_abs());
        if self.modified_ns < 0 {
            UNIX_EPOCH - distance
        } else {
            UNIX_EPOCH + distance
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    New,
    Modified,
    Unchanged,
}

/// Compares a file on disk with what the index remembers of it, if anything.
pub fn compare(known: Option<FileStamp>, seen: FileStamp) -> Change {
    match known {
        None => Change::New,
        Some(known) if known == seen => Change::Unchanged,
        Some(_) => Change::Modified,
    }
}

/// Folder of the library where the application writes down the moves.
pub const JOURNAL_FOLDER: &str = ".photo-journal";

/// Folders managed by the system, found at the root of a disk, or by the
/// application. They contain files the user has already deleted, or nothing of
/// theirs.
pub fn is_system_folder(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    matches!(
        name.as_str(),
        "$recycle.bin" | "system volume information" | "lost+found" | ".trash" | JOURNAL_FOLDER
    ) || name.starts_with(".trash-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_new_modified_and_unchanged_files() {
        let stamp = FileStamp::new(10, UNIX_EPOCH + Duration::from_secs(5));
        let resized = FileStamp { size: 11, ..stamp };
        let touched = FileStamp {
            modified_ns: stamp.modified_ns + 1,
            ..stamp
        };

        assert_eq!(compare(None, stamp), Change::New);
        assert_eq!(compare(Some(stamp), stamp), Change::Unchanged);
        assert_eq!(compare(Some(stamp), resized), Change::Modified);
        assert_eq!(compare(Some(stamp), touched), Change::Modified);
    }

    #[test]
    fn supports_dates_before_1970() {
        let stamp = FileStamp::new(0, UNIX_EPOCH - Duration::from_secs(1));
        assert_eq!(stamp.modified_ns, -1_000_000_000);
        assert_eq!(stamp.modified(), UNIX_EPOCH - Duration::from_secs(1));
    }

    #[test]
    fn recognises_system_folders_only() {
        for name in [
            "$RECYCLE.BIN",
            "System Volume Information",
            ".Trash-1000",
            JOURNAL_FOLDER,
        ] {
            assert!(is_system_folder(name), "{name}");
        }
        assert!(!is_system_folder("Vacances"));
    }
}
