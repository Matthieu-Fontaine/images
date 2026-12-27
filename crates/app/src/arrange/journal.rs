//! Journal of the moves, kept inside the library. Unlike the index, it cannot be
//! rebuilt: it is what allows an interruption to be understood, and a move to be
//! undone.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use photo_core::inventory::{FileStamp, JOURNAL_FOLDER};
use photo_core::relative_path::RelativePath;
use rusqlite::{Connection, ErrorCode, params};

use super::Relocation;

const SCHEMA: &str = include_str!("journal.sql");
const SCHEMA_VERSION: i64 = 1;

#[derive(Debug, thiserror::Error)]
pub enum JournalError {
    #[error("impossible de créer le journal des déplacements ({0})")]
    Folder(io::Error),
    #[error("une autre opération utilise le journal des déplacements")]
    InUse,
    #[error("le journal des déplacements a été créé par une version plus récente")]
    TooRecent,
    #[error("le journal des déplacements contient un chemin non valide : {0}")]
    InvalidPath(String),
    #[error("erreur du journal des déplacements : {0}")]
    Database(rusqlite::Error),
}

impl From<rusqlite::Error> for JournalError {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::InUse,
            _ => Self::Database(error),
        }
    }
}

type Result<T> = std::result::Result<T, JournalError>;

/// How a planned move ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settlement {
    Moved,
    Refused { reason: String },
    Uncertain,
}

/// A move whose result is not known yet.
#[derive(Debug)]
pub struct Planned {
    pub id: i64,
    pub relocation: Relocation,
}

/// While it is open, no other instance of the application can use the journal.
pub struct Journal {
    connection: Connection,
}

impl Journal {
    /// Opens the journal of this library, creating it if needed.
    pub fn open(root: &Path) -> Result<Self> {
        let path = path(root);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(JournalError::Folder)?;
        }
        let mut connection = Connection::open(path)?;
        // Another instance keeps the journal for as long as its operation lasts:
        // say so at once rather than wait.
        connection.busy_timeout(std::time::Duration::ZERO)?;
        connection.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
        connection.pragma_update(None, "journal_mode", "DELETE")?;
        // Every commit reaches the disk before the next step, even if the power
        // is cut just after.
        connection.pragma_update(None, "synchronous", "EXTRA")?;
        connection.pragma_update(None, "foreign_keys", true)?;

        // Takes the lock, which the mode above keeps after the commit.
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Exclusive)?;
        let version: i64 =
            transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
        match version {
            0 => {
                transaction.execute_batch(SCHEMA)?;
                transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            SCHEMA_VERSION => {}
            _ => return Err(JournalError::TooRecent),
        }
        transaction.commit()?;
        Ok(Self { connection })
    }

    /// Same, but a library where nothing was ever moved is left untouched.
    pub fn open_existing(root: &Path) -> Result<Option<Self>> {
        if path(root).try_exists().map_err(JournalError::Folder)? {
            Self::open(root).map(Some)
        } else {
            Ok(None)
        }
    }

    /// Writes down what is about to be done, all at once.
    pub fn plan(&mut self, relocations: &[Relocation]) -> Result<Vec<i64>> {
        let transaction = self.connection.transaction()?;
        transaction.execute(
            "INSERT INTO operation (started_at) VALUES (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))",
            [],
        )?;
        let operation = transaction.last_insert_rowid();
        let ids = {
            let mut statement = transaction.prepare(
                "INSERT INTO relocation (operation_id, source, destination, size, modified_ns)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            relocations
                .iter()
                .map(|relocation| {
                    statement.insert(params![
                        operation,
                        relocation.source.as_str(),
                        relocation.destination.as_str(),
                        relocation.stamp.size.cast_signed(),
                        relocation.stamp.modified_ns
                    ])
                })
                .collect::<rusqlite::Result<_>>()?
        };
        transaction.commit()?;
        Ok(ids)
    }

    pub fn settle(&self, id: i64, settlement: &Settlement) -> Result<()> {
        let (state, reason) = match settlement {
            Settlement::Moved => ("moved", None),
            Settlement::Refused { reason } => ("refused", Some(reason)),
            Settlement::Uncertain => ("uncertain", None),
        };
        self.connection
            .prepare_cached(
                "UPDATE relocation
                 SET state = ?2, reason = ?3, settled_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                 WHERE id = ?1",
            )?
            .execute(params![id, state, reason])?;
        Ok(())
    }

    /// Moves left without a result by an interruption.
    pub fn planned(&self) -> Result<Vec<Planned>> {
        let mut statement = self.connection.prepare(
            "SELECT id, source, destination, size, modified_ns FROM relocation
             WHERE state = 'planned' ORDER BY id",
        )?;
        let mut rows = statement.query([])?;
        let mut planned = Vec::new();
        while let Some(row) = rows.next()? {
            planned.push(Planned {
                id: row.get(0)?,
                relocation: Relocation {
                    source: stored_path(row.get(1)?)?,
                    destination: stored_path(row.get(2)?)?,
                    stamp: FileStamp {
                        // SQLite integers are signed; this conversion loses nothing.
                        size: row.get::<_, i64>(3)?.cast_unsigned(),
                        modified_ns: row.get(4)?,
                    },
                },
            });
        }
        Ok(planned)
    }

    /// States of all the moves, in order.
    #[cfg(test)]
    pub fn states(&self) -> Vec<String> {
        let mut statement = self
            .connection
            .prepare("SELECT state FROM relocation ORDER BY id")
            .unwrap();
        let rows = statement.query_map([], |row| row.get(0)).unwrap();
        rows.collect::<rusqlite::Result<_>>().unwrap()
    }
}

fn path(root: &Path) -> PathBuf {
    root.join(JOURNAL_FOLDER).join("journal.sqlite")
}

fn stored_path(path: String) -> Result<RelativePath> {
    RelativePath::new(Path::new(&path)).ok_or(JournalError::InvalidPath(path))
}
