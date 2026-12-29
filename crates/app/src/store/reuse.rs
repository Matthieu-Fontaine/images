//! What other libraries already know about the files of this one.
//!
//! Each opened folder is a library of its own, with its own paths. Opening
//! `D:\Photos` then `D:\Photos\2019` makes two of them share the same files.

use std::path::Path;

use photo_core::media_kind::MediaKind;
use photo_core::relative_path::RelativePath;
use rusqlite::params;

use super::{PendingFile, Result, Saved, Store, StoreError, photo_details, stored_path};
use crate::media::PhotoDetails;

/// Another library that contains this one, or that this one contains.
#[derive(Debug)]
pub struct Overlap {
    other_root: String,
    /// What precedes the paths of the shared files in this library, then in the
    /// other. One of them is empty: that of the innermost library.
    prefix: String,
    other_prefix: String,
}

/// A pending file that another library has already read.
#[derive(Debug)]
pub struct AlreadyRead {
    pub file: PendingFile,
    pub kind: MediaKind,
    pub hash: blake3::Hash,
    pub result: ReadResult,
    /// The same file in the other library.
    other_id: i64,
}

#[derive(Debug)]
pub enum ReadResult {
    Photo(PhotoDetails),
    Video {
        has_thumbnail: bool,
    },
    /// Its content cannot be decoded, for this reason.
    Failed(String),
}

impl Store {
    pub fn overlaps(&self, root: &str) -> Result<Vec<Overlap>> {
        let mut statement = self
            .connection
            .prepare("SELECT root FROM library WHERE root <> ?1 ORDER BY id")?;
        let others = statement.query_map([root], |row| row.get::<_, String>(0))?;
        let mut overlaps = Vec::new();
        for other_root in others {
            let other_root = other_root?;
            let (prefix, other_prefix) = (
                prefix_between(root, &other_root),
                prefix_between(&other_root, root),
            );
            if prefix.is_some() || other_prefix.is_some() {
                overlaps.push(Overlap {
                    other_root,
                    prefix: prefix.unwrap_or_default(),
                    other_prefix: other_prefix.unwrap_or_default(),
                });
            }
        }
        Ok(overlaps)
    }

    /// Pending files that the other library has read, and that have not changed
    /// since: same place, size and modification date, as for any inventory.
    pub fn already_read(&self, root: &str, overlap: &Overlap) -> Result<Vec<AlreadyRead>> {
        let mut statement = self.connection.prepare(
            "SELECT iif(other.taken_at_source = 'exif', other.taken_at, NULL),
                    other.width, other.height, other.incomplete,
                    new.id, new.path, new.size, new.kind = 'video',
                    other.id, other.hash, other.has_thumbnail,
                    iif(other.status = 'failed', other.error, NULL)
             FROM photo AS new JOIN photo AS other
                  ON other.path = ?4 || substr(new.path, length(?3) + 1)
                 AND other.size = new.size AND other.modified_ns = new.modified_ns
                 AND other.kind = new.kind
             WHERE new.library_id = (SELECT id FROM library WHERE root = ?1)
               AND other.library_id = (SELECT id FROM library WHERE root = ?2)
               AND new.status = 'pending' AND new.missing = 0
               AND substr(new.path, 1, length(?3)) = ?3
               AND other.status <> 'pending'
             ORDER BY new.path",
        )?;
        let mut rows = statement.query(params![
            root,
            overlap.other_root,
            overlap.prefix,
            overlap.other_prefix
        ])?;
        let mut files = Vec::new();
        while let Some(row) = rows.next()? {
            let kind = if row.get(7)? {
                MediaKind::Video
            } else {
                MediaKind::Photo
            };
            let result = match (row.get(11)?, kind) {
                (Some(error), _) => ReadResult::Failed(error),
                (None, MediaKind::Photo) => ReadResult::Photo(photo_details(row, 0)?),
                (None, MediaKind::Video) => ReadResult::Video {
                    has_thumbnail: row.get(10)?,
                },
            };
            let hash: String = row.get(9)?;
            files.push(AlreadyRead {
                file: PendingFile {
                    id: row.get(4)?,
                    path: stored_path(row.get(5)?)?,
                    // SQLite integers are signed; this conversion loses nothing.
                    size: row.get::<_, i64>(6)?.cast_unsigned(),
                },
                kind,
                hash: blake3::Hash::from_hex(&hash).map_err(|_| StoreError::InvalidHash(hash))?,
                result,
                other_id: row.get(8)?,
            });
        }
        Ok(files)
    }

    /// Saves the file as if it had just been read, so that a moved one is
    /// recognised too. `None` if its content cannot be decoded.
    ///
    /// Without `with_video_details`, FFmpeg will look at the video again.
    pub fn save_already_read(
        &self,
        known: &AlreadyRead,
        with_video_details: bool,
    ) -> Result<Option<Saved>> {
        let transaction = self.connection.unchecked_transaction()?;
        let (id, saved) = match &known.result {
            ReadResult::Failed(error) => {
                self.save_failed(known.file.id, &known.hash, error)?;
                (known.file.id, None)
            }
            ReadResult::Photo(details) => {
                let (id, saved) = self.record_done(&known.file, &known.hash, Some(details))?;
                (id, Some(saved))
            }
            ReadResult::Video { .. } => {
                let (id, saved) = self.record_done(&known.file, &known.hash, None)?;
                (id, Some(saved))
            }
        };
        // What the other library has not looked for yet stays to be looked for.
        self.connection
            .prepare_cached(
                "UPDATE photo SET latitude = other.latitude, longitude = other.longitude,
                                  position_checked = 1
                 FROM photo AS other
                 WHERE photo.id = ?1 AND other.id = ?2 AND other.position_checked = 1",
            )?
            .execute([id, known.other_id])?;
        if with_video_details {
            self.connection
                .prepare_cached(
                    "UPDATE photo SET duration_ms = other.duration_ms,
                                      has_thumbnail = other.has_thumbnail,
                                      taken_at = other.taken_at,
                                      taken_at_source = other.taken_at_source,
                                      details_checked = 1
                     FROM photo AS other
                     WHERE photo.id = ?1 AND other.id = ?2
                       AND other.kind = 'video' AND other.details_checked = 1",
                )?
                .execute([id, known.other_id])?;
        }
        transaction.commit()?;
        Ok(saved)
    }
}

/// Path of `inner` inside `outer`, followed by '/'. `None` if it is elsewhere.
fn prefix_between(outer: &str, inner: &str) -> Option<String> {
    // Compares whole names: "D:\all2" is not inside "D:\all".
    let inside = Path::new(inner).strip_prefix(outer).ok()?;
    let inside = RelativePath::new(inside)?;
    Some(format!("{inside}/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_folder_names_overlap() {
        let between = |outer, inner| prefix_between(outer, inner);
        assert_eq!(between("/all", "/all/a/b").as_deref(), Some("a/b/"));
        assert_eq!(between("/", "/all").as_deref(), Some("all/"));
        assert_eq!(between("/all/a", "/all"), None);
        assert_eq!(between("/all", "/all2"), None);
    }

    /// The form in which Windows gives a folder once it has been checked.
    #[cfg(windows)]
    #[test]
    fn a_whole_disk_contains_its_folders() {
        let prefix = prefix_between(r"\\?\D:\", r"\\?\D:\all\Été");
        assert_eq!(prefix.as_deref(), Some("all/Été/"));
        assert_eq!(prefix_between(r"\\?\C:\", r"\\?\D:\all"), None);
    }
}
