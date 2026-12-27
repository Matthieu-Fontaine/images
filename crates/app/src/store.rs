//! SQLite index: what the application remembers about the library.

use std::path::Path;

use photo_core::inventory::FileStamp;
use photo_core::relative_path::RelativePath;
use rusqlite::{Connection, OptionalExtension, Transaction, params};

const SCHEMA_VERSION: i64 = 1;
const SCHEMA: &str = include_str!("store/schema.sql");

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("erreur de l'index : {0}")]
    Database(#[from] rusqlite::Error),
    #[error("l'index a été créé par une version plus récente de l'application")]
    TooRecent,
}

type Result<T> = std::result::Result<T, StoreError>;

pub struct Store {
    connection: Connection,
}

impl Store {
    /// Opens the index of this data folder, creating it if needed.
    pub fn open(data_dir: &Path) -> Result<Self> {
        let mut connection = Connection::open(data_dir.join("index.sqlite"))?;
        // WAL lets the interface read the index while a scan writes to it.
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "foreign_keys", true)?;

        let transaction = connection.transaction()?;
        let version: i64 =
            transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
        match version {
            0 => {
                transaction.execute_batch(SCHEMA)?;
                transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            SCHEMA_VERSION => {}
            _ => return Err(StoreError::TooRecent),
        }
        transaction.commit()?;
        Ok(Self { connection })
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
            .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        drop(store);

        assert!(matches!(
            Store::open(folder.path()),
            Err(StoreError::TooRecent)
        ));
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
