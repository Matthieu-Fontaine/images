//! SQLite index: what the application remembers about the library.

mod duplicates;
mod gallery;
mod imports;
mod moves;
mod positions;
mod reuse;
mod videos;

use std::collections::HashMap;
use std::path::Path;

use photo_core::capture_date::CaptureDate;
use photo_core::inventory::FileStamp;
use photo_core::media_kind::MediaKind;
use photo_core::moves::choose_origin;
use photo_core::relative_path::RelativePath;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use serde::Serialize;

use crate::media::PhotoDetails;

pub use duplicates::{Duplicates, PhotoCopy};
pub use gallery::{FileCounts, FolderGroup, GalleryPhoto, Group};
pub use imports::KnownFile;
pub use moves::PhotoPlace;
pub use positions::{MapPhoto, Place, PositionCounts};
pub use reuse::ReadResult;
pub use videos::{UncheckedVideo, VideoDetails};

/// Applied in order, once each. A migration that has been released is never
/// edited: changing the schema means adding a file.
const MIGRATIONS: [&str; 7] = [
    include_str!("store/migrations/0001_inventory.sql"),
    include_str!("store/migrations/0002_processing.sql"),
    include_str!("store/migrations/0003_moves_and_issues.sql"),
    include_str!("store/migrations/0004_gallery.sql"),
    include_str!("store/migrations/0005_positions.sql"),
    include_str!("store/migrations/0006_videos.sql"),
    include_str!("store/migrations/0007_video_details.sql"),
];

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("erreur de l'index : {0}")]
    Database(#[from] rusqlite::Error),
    #[error("l'index a été créé par une version plus récente de l'application")]
    TooRecent,
    #[error("l'index contient un chemin non valide : {0}")]
    InvalidPath(String),
    #[error("l'index contient une empreinte non valide : {0}")]
    InvalidHash(String),
}

type Result<T> = std::result::Result<T, StoreError>;

/// A photo or a video waiting to be read.
#[derive(Debug)]
pub struct PendingFile {
    pub id: i64,
    pub path: RelativePath,
    pub size: u64,
}

/// What became of a processed file in the index.
#[derive(Debug, PartialEq, Eq)]
pub enum Saved {
    /// Never read before.
    Added,
    /// Its content has changed since it was last read.
    Modified,
    /// It was a missing file: it has been moved or renamed.
    Moved,
}

/// A file or folder the user should know about.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// Relative to the library root; empty for the root itself.
    pub path: String,
    pub reason: String,
}

pub struct Store {
    connection: Connection,
}

impl Store {
    /// Opens the index of this data folder, creating it if needed.
    pub fn open(data_dir: &Path) -> Result<Self> {
        let mut connection = Connection::open(data_dir.join("index.sqlite"))?;
        // WAL lets the interface read the index while a scan writes to it.
        connection.pragma_update(None, "journal_mode", "WAL")?;
        // With WAL, NORMAL cannot corrupt the index. A power cut may lose the
        // latest results, which the next scan computes again.
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        migrate(&mut connection)?;
        Ok(Self { connection })
    }

    /// Files to process, folder by folder to spare hard disks.
    pub fn pending(&self, root: &str, kind: MediaKind) -> Result<Vec<PendingFile>> {
        let mut statement = self.connection.prepare(
            "SELECT photo.id, path, size FROM photo JOIN library ON library.id = library_id
             WHERE root = ?1 AND kind = ?2 AND status = 'pending' AND missing = 0
             ORDER BY path",
        )?;
        let rows = statement.query_map([root, kind_name(kind)], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get::<_, i64>(2)?))
        })?;
        rows.map(|row| {
            let (id, path, size) = row?;
            Ok(PendingFile {
                id,
                path: stored_path(path)?,
                size: size.cast_unsigned(),
            })
        })
        .collect()
    }

    /// Details of the missing photos, by content hash. A new photo with the same
    /// content does not need to be decoded again.
    pub fn missing_photo_details(&self, root: &str) -> Result<HashMap<String, PhotoDetails>> {
        let mut statement = self.connection.prepare(
            "SELECT hash, iif(taken_at_source = 'exif', taken_at, NULL), width, height, incomplete
             FROM photo JOIN library ON library.id = library_id
             WHERE root = ?1 AND kind = 'photo' AND missing = 1 AND status = 'done'",
        )?;
        let rows = statement.query_map([root], |row| Ok((row.get(0)?, photo_details(row, 1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Saves a processed file. If it is a missing one found at a new place, the
    /// row it had takes the new path, so that everything attached to it follows,
    /// and the row created by the inventory disappears.
    ///
    /// Without `details`, as for videos, only its content and the date of the
    /// file are known. A video that has moved keeps what FFmpeg said about it.
    pub fn save_done(
        &self,
        photo: &PendingFile,
        hash: &blake3::Hash,
        details: Option<&PhotoDetails>,
    ) -> Result<Saved> {
        // All or nothing: a move must never leave two rows, or none.
        let transaction = self.connection.unchecked_transaction()?;
        let (_, saved) = self.record_done(photo, hash, details)?;
        transaction.commit()?;
        Ok(saved)
    }

    /// Same, inside the transaction of the caller. Also returns the row the file
    /// has in the end.
    fn record_done(
        &self,
        photo: &PendingFile,
        hash: &blake3::Hash,
        details: Option<&PhotoDetails>,
    ) -> Result<(i64, Saved)> {
        let hash = hash.to_hex();
        let is_new = self.never_processed(photo.id)?;
        let origin = choose_origin(&photo.path, &self.missing_twins(photo.id, &hash)?);
        if let Some(origin) = origin {
            self.connection
                .prepare_cached(
                    "UPDATE photo SET (size, modified_ns, last_seen_scan, missing,
                                       latitude, longitude, position_checked) =
                         (SELECT size, modified_ns, last_seen_scan, 0,
                                 latitude, longitude, position_checked
                          FROM photo WHERE id = ?2)
                     WHERE id = ?1",
                )?
                .execute([origin, photo.id])?;
            // Two rows cannot share a path, even for a moment.
            self.connection
                .prepare_cached("DELETE FROM photo WHERE id = ?1")?
                .execute([photo.id])?;
            self.connection
                .prepare_cached("UPDATE photo SET path = ?2 WHERE id = ?1")?
                .execute(params![origin, photo.path.as_str()])?;
        }

        // Without a camera date, SQLite converts the file's date to local time.
        let keeps_date = origin.is_some() && details.is_none();
        let id = origin.unwrap_or(photo.id);
        self.connection
            .prepare_cached(
                "UPDATE photo SET
                     status = 'done',
                     error = NULL,
                     hash = ?2,
                     taken_at = coalesce(
                         ?3,
                         iif(?7 AND taken_at_source <> 'file', taken_at, NULL),
                         strftime('%Y-%m-%dT%H:%M:%S',
                                  modified_ns / 1000000000, 'unixepoch', 'localtime'),
                         '1970-01-01T00:00:00'),
                     taken_at_source = CASE
                         WHEN ?3 IS NOT NULL THEN 'exif'
                         WHEN ?7 THEN taken_at_source
                         ELSE 'file' END,
                     width = ?4,
                     height = ?5,
                     incomplete = ?6
                 WHERE id = ?1",
            )?
            .execute(params![
                id,
                hash.as_str(),
                details.and_then(|details| details.taken.as_ref().map(CaptureDate::as_str)),
                details.map(|details| details.width),
                details.map(|details| details.height),
                details.is_some_and(|details| details.incomplete),
                keeps_date
            ])?;
        let saved = match origin {
            Some(_) => Saved::Moved,
            None if is_new => Saved::Added,
            None => Saved::Modified,
        };
        Ok((id, saved))
    }

    /// Never processed means neither dated nor in error.
    fn never_processed(&self, id: i64) -> Result<bool> {
        Ok(self
            .connection
            .prepare_cached("SELECT taken_at IS NULL AND error IS NULL FROM photo WHERE id = ?1")?
            .query_row([id], |row| row.get(0))?)
    }

    /// Missing photos with this content, provided that photo `id` is new. A photo
    /// already known at this path keeps its own identity when its content changes.
    fn missing_twins(&self, id: i64, hash: &str) -> Result<Vec<(i64, RelativePath)>> {
        // The same condition as in never_processed.
        let mut statement = self.connection.prepare_cached(
            "SELECT twin.id, twin.path
             FROM photo AS new JOIN photo AS twin ON twin.library_id = new.library_id
             WHERE new.id = ?1 AND new.taken_at IS NULL AND new.error IS NULL
               AND twin.kind = new.kind AND twin.hash = ?2 AND twin.missing = 1
             ORDER BY twin.id",
        )?;
        let rows = statement.query_map(params![id, hash], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.map(|row| {
            let (id, path) = row?;
            Ok((id, stored_path(path)?))
        })
        .collect()
    }

    /// Remembers that a photo could not be read during this scan.
    pub fn save_issue(&self, root: &str, path: &str, reason: &str) -> Result<()> {
        self.connection
            .prepare_cached(
                "INSERT INTO scan_issue (library_id, path, reason)
                 SELECT id, ?2, ?3 FROM library WHERE root = ?1",
            )?
            .execute([root, path, reason])?;
        Ok(())
    }

    /// Whether this scan has already reported this file, or a folder above it.
    pub fn has_issue(&self, root: &str, path: &str) -> Result<bool> {
        Ok(self
            .connection
            .prepare_cached(
                "SELECT EXISTS (
                     SELECT 1 FROM scan_issue
                     WHERE library_id = (SELECT id FROM library WHERE root = ?1)
                       AND (path IN ('', ?2) OR substr(?2, 1, length(path) + 1) = path || '/'))",
            )?
            .query_row([root, path], |row| row.get(0))?)
    }

    /// Everything the user should know about: photos that are damaged, and
    /// what the latest scan could not list or read.
    pub fn problems(&self, root: &str) -> Result<Vec<Problem>> {
        // Sorted below rather than by SQLite, which would then read the whole
        // library in order instead of using the small indexes made for this.
        let mut statement = self.connection.prepare(
            "SELECT path, error FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND status = 'failed' AND missing = 0
             UNION ALL
             SELECT path, 'image incomplète, la fin du fichier manque'
             FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND status = 'done' AND incomplete = 1 AND missing = 0
             UNION ALL
             SELECT path, reason FROM scan_issue JOIN library ON library.id = library_id
             WHERE root = ?1",
        )?;
        let rows = statement.query_map([root], |row| {
            Ok(Problem {
                path: row.get(0)?,
                reason: row.get(1)?,
            })
        })?;
        let mut problems: Vec<Problem> = rows.collect::<rusqlite::Result<_>>()?;
        problems.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(problems)
    }

    /// Photos once processed and no longer found anywhere.
    pub fn missing_count(&self, root: &str) -> Result<usize> {
        let count: i64 = self.connection.query_row(
            "SELECT count(*) FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND missing = 1 AND taken_at IS NOT NULL",
            [root],
            |row| row.get(0),
        )?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    pub fn save_failed(&self, id: i64, hash: &blake3::Hash, error: &str) -> Result<()> {
        self.connection
            .prepare_cached(
                "UPDATE photo SET status = 'failed', error = ?3, hash = ?2 WHERE id = ?1",
            )?
            .execute(params![id, hash.to_hex().as_str(), error])?;
        Ok(())
    }

    /// Starts an inventory of the library located at `root`.
    pub fn begin_inventory(&mut self, root: &str) -> Result<InventoryWriter<'_>> {
        let transaction = self.connection.transaction()?;
        let (library_id, scan_number) = transaction.query_row(
            "INSERT INTO library (root) VALUES (?1)
             ON CONFLICT (root) DO UPDATE SET scan_number = scan_number + 1
             RETURNING id, scan_number",
            [root],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        // The new inventory replaces what the previous scan reported.
        transaction.execute("DELETE FROM scan_issue WHERE library_id = ?1", [library_id])?;
        Ok(InventoryWriter {
            transaction,
            library_id,
            scan_number,
        })
    }
}

/// How the index writes the kind of a file.
fn kind_name(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Photo => "photo",
        MediaKind::Video => "video",
    }
}

/// Reads the capture date, width, height and incompleteness of a photo, from four
/// columns in this order. The date must be null unless it comes from the camera.
fn photo_details(row: &Row<'_>, first: usize) -> rusqlite::Result<PhotoDetails> {
    let taken: Option<String> = row.get(first)?;
    Ok(PhotoDetails {
        taken: taken.as_deref().and_then(CaptureDate::from_iso),
        width: row.get(first + 1)?,
        height: row.get(first + 2)?,
        incomplete: row.get(first + 3)?,
    })
}

fn stored_path(path: String) -> Result<RelativePath> {
    RelativePath::new(Path::new(&path)).ok_or(StoreError::InvalidPath(path))
}

fn migrate(connection: &mut Connection) -> Result<()> {
    let transaction = connection.transaction()?;
    let version: usize = transaction.pragma_query_value(None, "user_version", |row| {
        Ok(usize::try_from(row.get::<_, i64>(0)?).unwrap_or(usize::MAX))
    })?;
    let missing = MIGRATIONS.get(version..).ok_or(StoreError::TooRecent)?;
    // Writing would fail while a scan writes, and the analysis of the faces may
    // open the index at that moment.
    if missing.is_empty() {
        return Ok(());
    }
    for migration in missing {
        transaction.execute_batch(migration)?;
    }
    transaction.pragma_update(None, "user_version", MIGRATIONS.len() as i64)?;
    Ok(transaction.commit()?)
}

/// Records one inventory. Nothing is saved until [`commit`](Self::commit):
/// dropping the writer, or a crash, leaves the index as it was.
pub struct InventoryWriter<'connection> {
    transaction: Transaction<'connection>,
    library_id: i64,
    scan_number: i64,
}

impl InventoryWriter<'_> {
    pub fn known_stamp(&self, path: &RelativePath) -> Result<Option<FileStamp>> {
        let stamp = self
            .transaction
            .prepare_cached(
                "SELECT size, modified_ns FROM photo WHERE library_id = ?1 AND path = ?2",
            )?
            .query_row(params![self.library_id, path.as_str()], |row| {
                Ok(FileStamp {
                    // SQLite integers are signed; this conversion loses nothing.
                    size: row.get::<_, i64>(0)?.cast_unsigned(),
                    modified_ns: row.get(1)?,
                })
            })
            .optional()?;
        Ok(stamp)
    }

    /// Records a new or modified file, to be processed.
    pub fn save_pending(
        &self,
        kind: MediaKind,
        path: &RelativePath,
        stamp: FileStamp,
    ) -> Result<()> {
        self.transaction
            .prepare_cached(
                "INSERT INTO photo
                     (library_id, path, size, modified_ns, status, last_seen_scan, kind)
                 VALUES (?1, ?2, ?3, ?4, 'pending', ?5, ?6)
                 ON CONFLICT (library_id, path) DO UPDATE SET
                     size = excluded.size,
                     modified_ns = excluded.modified_ns,
                     status = excluded.status,
                     -- What was read no longer describes the file.
                     hash = NULL,
                     latitude = NULL,
                     longitude = NULL,
                     position_checked = 0,
                     duration_ms = NULL,
                     has_thumbnail = 0,
                     details_checked = 0,
                     last_seen_scan = excluded.last_seen_scan,
                     missing = 0",
            )?
            .execute(params![
                self.library_id,
                path.as_str(),
                stamp.size.cast_signed(),
                stamp.modified_ns,
                self.scan_number,
                kind_name(kind)
            ])?;
        Ok(())
    }

    /// Records that an unchanged photo is still there.
    pub fn mark_seen(&self, path: &RelativePath) -> Result<()> {
        self.transaction
            .prepare_cached(
                "UPDATE photo SET last_seen_scan = ?3, missing = 0
                 WHERE library_id = ?1 AND path = ?2",
            )?
            .execute(params![self.library_id, path.as_str(), self.scan_number])?;
        Ok(())
    }

    /// Leaves alone what could not be checked: a file, a folder with everything
    /// under it, or the whole library if `path` is empty. An unreadable folder
    /// does not mean its photos are gone.
    pub fn keep_unverified(&self, path: &str) -> Result<()> {
        self.transaction
            .prepare_cached(
                "UPDATE photo SET last_seen_scan = ?3
                 WHERE library_id = ?1
                   AND (?2 = '' OR path = ?2 OR substr(path, 1, length(?2) + 1) = ?2 || '/')",
            )?
            .execute(params![self.library_id, path, self.scan_number])?;
        Ok(())
    }

    pub fn save_issue(&self, path: &str, reason: &str) -> Result<()> {
        self.transaction
            .prepare_cached(
                "INSERT INTO scan_issue (library_id, path, reason) VALUES (?1, ?2, ?3)",
            )?
            .execute(params![self.library_id, path, reason])?;
        Ok(())
    }

    /// Marks as missing the photos this inventory did not meet, and returns how
    /// many were not already missing. No row is ever deleted.
    pub fn mark_missing(&self) -> Result<usize> {
        Ok(self.transaction.execute(
            "UPDATE photo SET missing = 1
             WHERE library_id = ?1 AND last_seen_scan <> ?2 AND missing = 0",
            [self.library_id, self.scan_number],
        )?)
    }

    pub fn has_present_files(&self) -> Result<bool> {
        Ok(self.transaction.query_row(
            "SELECT EXISTS (SELECT 1 FROM photo WHERE library_id = ?1 AND missing = 0)",
            [self.library_id],
            |row| row.get(0),
        )?)
    }

    pub fn pending_count(&self) -> Result<usize> {
        let count: i64 = self.transaction.query_row(
            "SELECT count(*) FROM photo
             WHERE library_id = ?1 AND status = 'pending' AND missing = 0",
            [self.library_id],
            |row| row.get(0),
        )?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    pub fn commit(self) -> Result<()> {
        Ok(self.transaction.commit()?)
    }
}

/// What tests check about a photo.
#[cfg(test)]
pub struct StoredPhoto {
    pub id: i64,
    pub missing: bool,
    pub status: String,
    pub hash: Option<String>,
    pub taken_at: Option<String>,
    pub taken_at_source: Option<String>,
}

#[cfg(test)]
impl Store {
    pub fn photo_count(&self) -> i64 {
        self.connection
            .query_row("SELECT count(*) FROM photo", [], |row| row.get(0))
            .unwrap()
    }

    pub fn position(&self, path: &str) -> Option<(f64, f64)> {
        self.connection
            .query_row(
                "SELECT latitude, longitude FROM photo WHERE path = ?1",
                [path],
                |row| Ok(row.get::<_, Option<f64>>(0)?.zip(row.get(1)?)),
            )
            .unwrap()
    }

    /// Back to what an index made before positions existed contains.
    pub fn forget_positions(&self) {
        self.connection
            .execute_batch(
                "UPDATE photo SET latitude = NULL, longitude = NULL, position_checked = 0",
            )
            .unwrap();
    }

    pub fn photo(&self, path: &str) -> StoredPhoto {
        self.connection
            .query_row(
                "SELECT status, hash, taken_at, taken_at_source, id, missing
                 FROM photo WHERE path = ?1",
                [path],
                |row| {
                    Ok(StoredPhoto {
                        status: row.get(0)?,
                        hash: row.get(1)?,
                        taken_at: row.get(2)?,
                        taken_at_source: row.get(3)?,
                        id: row.get(4)?,
                        missing: row.get(5)?,
                    })
                },
            )
            .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestFolder;

    #[test]
    fn refuses_an_index_from_a_newer_version() {
        let folder = TestFolder::new();
        let store = Store::open(folder.path()).unwrap();
        store
            .connection
            .pragma_update(None, "user_version", MIGRATIONS.len() as i64 + 1)
            .unwrap();
        drop(store);

        assert!(matches!(
            Store::open(folder.path()),
            Err(StoreError::TooRecent)
        ));
    }

    #[test]
    fn opens_while_another_connection_writes() {
        let folder = TestFolder::new();
        let writer = Store::open(folder.path()).unwrap();
        let transaction = writer.connection.unchecked_transaction().unwrap();
        transaction
            .execute("INSERT INTO library (root) VALUES ('photos')", [])
            .unwrap();
        // Would fail after a long wait if opening wrote anything.
        assert!(Store::open(folder.path()).is_ok());
    }

    #[test]
    fn upgrades_an_index_from_a_previous_version_without_losing_it() {
        let folder = TestFolder::new();
        let old = Connection::open(folder.path().join("index.sqlite")).unwrap();
        old.execute_batch(MIGRATIONS[0]).unwrap();
        old.execute_batch(
            "PRAGMA user_version = 1;
             INSERT INTO library (root) VALUES ('root');
             INSERT INTO photo (library_id, path, size, modified_ns, status, last_seen_scan)
             VALUES (1, 'a.jpg', 1, 1, 'pending', 1);",
        )
        .unwrap();
        drop(old);

        let store = Store::open(folder.path()).unwrap();
        // Everything known before videos existed is a photo.
        let pending = |kind| store.pending("root", kind).unwrap().len();
        assert_eq!(pending(MediaKind::Photo), 1);
        assert_eq!(pending(MediaKind::Video), 0);
        assert_eq!(store.photo("a.jpg").hash, None);
    }

    #[test]
    fn positions_do_not_send_photos_back_to_processing() {
        let folder = TestFolder::new();
        let old = Connection::open(folder.path().join("index.sqlite")).unwrap();
        for migration in &MIGRATIONS[..4] {
            old.execute_batch(migration).unwrap();
        }
        old.execute_batch(
            "PRAGMA user_version = 4;
             INSERT INTO library (root) VALUES ('root');
             INSERT INTO photo (library_id, path, size, modified_ns, status, last_seen_scan)
             VALUES (1, 'a.jpg', 1, 1, 'done', 1);",
        )
        .unwrap();
        drop(old);

        let store = Store::open(folder.path()).unwrap();
        assert!(store.pending("root", MediaKind::Photo).unwrap().is_empty());
        assert_eq!(store.photo("a.jpg").status, "done");
        assert_eq!(store.unchecked_positions("root").unwrap().len(), 1);
    }

    #[test]
    fn unreadable_folder_protects_its_photos_but_not_its_neighbours() {
        let folder = TestFolder::new();
        let mut store = Store::open(folder.path()).unwrap();
        let stamp = FileStamp {
            size: 1,
            modified_ns: 1,
        };
        let path = |text: &str| RelativePath::new(Path::new(text)).unwrap();

        let first = store.begin_inventory("root").unwrap();
        for photo in [
            "été_1/a.jpg",
            "été_1/sub/b.jpg",
            "été_1-bis/c.jpg",
            "étéX1/d.jpg",
        ] {
            first
                .save_pending(MediaKind::Photo, &path(photo), stamp)
                .unwrap();
        }
        first.commit().unwrap();

        let second = store.begin_inventory("root").unwrap();
        second.keep_unverified("été_1").unwrap();
        assert_eq!(second.mark_missing().unwrap(), 2);
        assert_eq!(second.pending_count().unwrap(), 2);
    }
}
