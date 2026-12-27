//! SQLite index: what the application remembers about the library.

use std::path::Path;

use photo_core::capture_date::CaptureDate;
use photo_core::inventory::FileStamp;
use photo_core::relative_path::RelativePath;
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::media::AnalysedPhoto;

/// Applied in order, once each. A migration that has been released is never
/// edited: changing the schema means adding a file.
const MIGRATIONS: [&str; 2] = [
    include_str!("store/migrations/0001_inventory.sql"),
    include_str!("store/migrations/0002_processing.sql"),
];

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("erreur de l'index : {0}")]
    Database(#[from] rusqlite::Error),
    #[error("l'index a été créé par une version plus récente de l'application")]
    TooRecent,
    #[error("l'index contient un chemin non valide : {0}")]
    InvalidPath(String),
}

type Result<T> = std::result::Result<T, StoreError>;

/// A photo waiting to be read.
#[derive(Debug)]
pub struct PendingPhoto {
    pub id: i64,
    pub path: RelativePath,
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

    /// Photos to process, folder by folder to spare hard disks.
    pub fn pending_photos(&self, root: &str) -> Result<Vec<PendingPhoto>> {
        let mut statement = self.connection.prepare(
            "SELECT photo.id, path FROM photo JOIN library ON library.id = library_id
             WHERE root = ?1 AND status = 'pending' AND missing = 0
             ORDER BY path",
        )?;
        let rows = statement.query_map([root], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.map(|row| {
            let (id, path) = row?;
            let path = RelativePath::new(Path::new(&path)).ok_or(StoreError::InvalidPath(path))?;
            Ok(PendingPhoto { id, path })
        })
        .collect()
    }

    pub fn save_done(&self, id: i64, hash: &blake3::Hash, photo: &AnalysedPhoto) -> Result<()> {
        // Without a camera date, SQLite converts the file's date to local time.
        self.connection
            .prepare_cached(
                "UPDATE photo SET
                     status = 'done',
                     error = NULL,
                     hash = ?2,
                     taken_at = coalesce(
                         ?3,
                         strftime('%Y-%m-%dT%H:%M:%S',
                                  modified_ns / 1000000000, 'unixepoch', 'localtime'),
                         '1970-01-01T00:00:00'),
                     taken_at_source = iif(?3 IS NULL, 'file', 'exif'),
                     width = ?4,
                     height = ?5
                 WHERE id = ?1",
            )?
            .execute(params![
                id,
                hash.to_hex().as_str(),
                photo.taken.as_ref().map(CaptureDate::as_str),
                photo.width,
                photo.height
            ])?;
        Ok(())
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
        Ok(InventoryWriter {
            transaction,
            library_id,
            scan_number,
        })
    }
}

fn migrate(connection: &mut Connection) -> Result<()> {
    let transaction = connection.transaction()?;
    let version: usize = transaction.pragma_query_value(None, "user_version", |row| {
        Ok(usize::try_from(row.get::<_, i64>(0)?).unwrap_or(usize::MAX))
    })?;
    let missing = MIGRATIONS.get(version..).ok_or(StoreError::TooRecent)?;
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

    /// Records a new or modified photo, to be processed.
    pub fn save_pending(&self, path: &RelativePath, stamp: FileStamp) -> Result<()> {
        self.transaction
            .prepare_cached(
                "INSERT INTO photo (library_id, path, size, modified_ns, status, last_seen_scan)
                 VALUES (?1, ?2, ?3, ?4, 'pending', ?5)
                 ON CONFLICT (library_id, path) DO UPDATE SET
                     size = excluded.size,
                     modified_ns = excluded.modified_ns,
                     status = excluded.status,
                     -- The old hash no longer describes the file.
                     hash = NULL,
                     last_seen_scan = excluded.last_seen_scan,
                     missing = 0",
            )?
            .execute(params![
                self.library_id,
                path.as_str(),
                stamp.size.cast_signed(),
                stamp.modified_ns,
                self.scan_number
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

    /// Marks as missing the photos this inventory did not meet, and returns how
    /// many were not already missing. No row is ever deleted.
    pub fn mark_missing(&self) -> Result<usize> {
        Ok(self.transaction.execute(
            "UPDATE photo SET missing = 1
             WHERE library_id = ?1 AND last_seen_scan <> ?2 AND missing = 0",
            [self.library_id, self.scan_number],
        )?)
    }

    pub fn has_present_photos(&self) -> Result<bool> {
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
    pub status: String,
    pub hash: Option<String>,
    pub taken_at: Option<String>,
    pub taken_at_source: Option<String>,
}

#[cfg(test)]
impl Store {
    pub fn photo(&self, path: &str) -> StoredPhoto {
        self.connection
            .query_row(
                "SELECT status, hash, taken_at, taken_at_source FROM photo WHERE path = ?1",
                [path],
                |row| {
                    Ok(StoredPhoto {
                        status: row.get(0)?,
                        hash: row.get(1)?,
                        taken_at: row.get(2)?,
                        taken_at_source: row.get(3)?,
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
        assert_eq!(store.pending_photos("root").unwrap().len(), 1);
        assert_eq!(store.photo("a.jpg").hash, None);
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
            first.save_pending(&path(photo), stamp).unwrap();
        }
        first.commit().unwrap();

        let second = store.begin_inventory("root").unwrap();
        second.keep_unverified("été_1").unwrap();
        assert_eq!(second.mark_missing().unwrap(), 2);
        assert_eq!(second.pending_count().unwrap(), 2);
    }
}
