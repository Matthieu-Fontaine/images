//! Remembers the content of the files already read on phones. Reading a phone is
//! slow, and nearly everything on it is the same from one import to the next.

use std::path::Path;

use photo_core::inventory::FileStamp;
use photo_core::relative_path::RelativePath;
use rusqlite::{Connection, OptionalExtension, params};

/// Kept apart from the index, which says nothing about phones. Losing this file
/// only means reading the phones again.
pub struct Memory {
    connection: Connection,
    /// Serial number of the phone.
    phone: String,
}

impl Memory {
    pub fn open(data_dir: &Path, phone: &str) -> rusqlite::Result<Self> {
        let connection = Connection::open(data_dir.join("phones.sqlite"))?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        connection.execute(
            "CREATE TABLE IF NOT EXISTS phone_file (
                 phone       TEXT NOT NULL,
                 path        TEXT NOT NULL,
                 size        INTEGER NOT NULL,
                 modified_ns INTEGER NOT NULL,
                 hash        TEXT NOT NULL,
                 PRIMARY KEY (phone, path)
             ) WITHOUT ROWID",
            [],
        )?;
        connection.execute(
            "CREATE TABLE IF NOT EXISTS phone (
                 phone   TEXT PRIMARY KEY,
                 folders INTEGER NOT NULL
             ) WITHOUT ROWID",
            [],
        )?;
        Ok(Self {
            connection,
            phone: phone.to_owned(),
        })
    }

    /// Number of folders the latest whole listing met.
    pub fn folders(&self) -> Option<usize> {
        let folders: i64 = self
            .connection
            .query_row(
                "SELECT folders FROM phone WHERE phone = ?1",
                [&self.phone],
                |row| row.get(0),
            )
            // Unknown and unreadable are the same: no estimate.
            .ok()?;
        usize::try_from(folders).ok()
    }

    pub fn remember_folders(&self, folders: usize) -> rusqlite::Result<()> {
        self.connection.execute(
            "INSERT INTO phone (phone, folders) VALUES (?1, ?2)
             ON CONFLICT (phone) DO UPDATE SET folders = excluded.folders",
            params![self.phone, i64::try_from(folders).unwrap_or(i64::MAX)],
        )?;
        Ok(())
    }

    /// `None` if this file was never read, or has another size or date since.
    pub fn hash(&self, path: &RelativePath, stamp: FileStamp) -> Option<blake3::Hash> {
        let hash: Option<String> = self
            .connection
            .prepare_cached(
                "SELECT hash FROM phone_file
                 WHERE phone = ?1 AND path = ?2 AND size = ?3 AND modified_ns = ?4",
            )
            .and_then(|mut statement| {
                let key = params![
                    self.phone,
                    path.as_str(),
                    stamp.size.cast_signed(),
                    stamp.modified_ns
                ];
                statement.query_row(key, |row| row.get(0)).optional()
            })
            // Unreadable is the same as forgotten.
            .ok()?;
        blake3::Hash::from_hex(hash?).ok()
    }

    pub fn remember(
        &self,
        path: &RelativePath,
        stamp: FileStamp,
        hash: &blake3::Hash,
    ) -> rusqlite::Result<()> {
        self.connection
            .prepare_cached(
                "INSERT INTO phone_file (phone, path, size, modified_ns, hash)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (phone, path) DO UPDATE
                 SET size = excluded.size, modified_ns = excluded.modified_ns,
                     hash = excluded.hash",
            )?
            .execute(params![
                self.phone,
                path.as_str(),
                stamp.size.cast_signed(),
                stamp.modified_ns,
                hash.to_hex().as_str()
            ])?;
        Ok(())
    }
}
