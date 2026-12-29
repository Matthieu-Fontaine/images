//! Journal of the moves and imports, kept inside the library. Unlike the index, it
//! cannot be rebuilt: it is what allows an interruption to be understood, and a
//! move to be undone.

mod imports;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use photo_core::inventory::{FileStamp, JOURNAL_FOLDER};
use photo_core::relative_path::RelativePath;
use rusqlite::{Connection, ErrorCode, params};

use super::Relocation;

pub use imports::PlannedCopy;

/// Applied in order, once each. A migration used in a real library is never
/// edited: changing the format means adding a file.
const MIGRATIONS: [&str; 3] = [
    include_str!("journal/0001_moves.sql"),
    include_str!("journal/0002_undo.sql"),
    include_str!("journal/0003_imports.sql"),
];

/// How long to wait for the journal while the page reads the history.
const PATIENCE: Duration = Duration::from_millis(500);

#[derive(Debug, thiserror::Error)]
pub enum JournalError {
    #[error("impossible de créer le journal de la bibliothèque ({0})")]
    Folder(io::Error),
    #[error("une autre opération utilise le journal de la bibliothèque")]
    InUse,
    #[error("le journal de la bibliothèque a été créé par une version plus récente")]
    TooRecent,
    #[error("le journal de la bibliothèque contient un chemin non valide : {0}")]
    InvalidPath(String),
    #[error("erreur du journal de la bibliothèque : {0}")]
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

/// An operation written in the journal, and its moves in the order given.
#[derive(Debug)]
pub struct Plan {
    pub operation: i64,
    pub ids: Vec<i64>,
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
        // do not wait for it, only for a page being read.
        connection.busy_timeout(PATIENCE)?;
        connection.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
        connection.pragma_update(None, "journal_mode", "DELETE")?;
        // Every commit reaches the disk before the next step, even if the power
        // is cut just after.
        connection.pragma_update(None, "synchronous", "EXTRA")?;
        connection.pragma_update(None, "foreign_keys", true)?;

        // Takes the lock, which the mode above keeps after the commit.
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Exclusive)?;
        for migration in missing_migrations(&transaction)? {
            transaction.execute_batch(migration)?;
        }
        transaction.pragma_update(None, "user_version", MIGRATIONS.len() as i64)?;
        transaction.commit()?;
        Ok(Self { connection })
    }

    /// Same, but a library where nothing was ever moved or imported is left untouched.
    pub fn open_existing(root: &Path) -> Result<Option<Self>> {
        if path(root).try_exists().map_err(JournalError::Folder)? {
            Self::open(root).map(Some)
        } else {
            Ok(None)
        }
    }

    /// Writes down what is about to be done, all at once.
    pub fn plan(&mut self, relocations: &[Relocation]) -> Result<Plan> {
        let relocations = relocations.iter().map(|relocation| (relocation, None));
        self.write_plan(None, relocations)
    }

    /// Same, to go back on an operation. Each move names the one it reverses.
    pub fn plan_undo(&mut self, operation: i64, moves: &[(i64, Relocation)]) -> Result<Plan> {
        let relocations = moves
            .iter()
            .map(|(undone, relocation)| (relocation, Some(*undone)));
        self.write_plan(Some(operation), relocations)
    }

    fn write_plan<'a>(
        &mut self,
        undone_operation: Option<i64>,
        relocations: impl Iterator<Item = (&'a Relocation, Option<i64>)>,
    ) -> Result<Plan> {
        let transaction = self.connection.transaction()?;
        transaction.execute(
            "INSERT INTO operation (started_at, undoes)
             VALUES (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'), ?1)",
            [undone_operation],
        )?;
        let operation = transaction.last_insert_rowid();
        let ids = {
            let mut statement = transaction.prepare(
                "INSERT INTO relocation
                     (operation_id, source, destination, size, modified_ns, undoes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            relocations
                .map(|(relocation, undone)| {
                    statement.insert(params![
                        operation,
                        relocation.source.as_str(),
                        relocation.destination.as_str(),
                        relocation.stamp.size.cast_signed(),
                        relocation.stamp.modified_ns,
                        undone
                    ])
                })
                .collect::<rusqlite::Result<_>>()?
        };
        transaction.commit()?;
        Ok(Plan { operation, ids })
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

pub(super) fn path(root: &Path) -> PathBuf {
    root.join(JOURNAL_FOLDER).join("journal.sqlite")
}

fn missing_migrations(connection: &Connection) -> Result<&'static [&'static str]> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    usize::try_from(version)
        .ok()
        .and_then(|version| MIGRATIONS.get(version..))
        .ok_or(JournalError::TooRecent)
}

pub(super) fn is_outdated(connection: &Connection) -> Result<bool> {
    Ok(!missing_migrations(connection)?.is_empty())
}

pub(super) fn stored_path(path: String) -> Result<RelativePath> {
    RelativePath::new(Path::new(&path)).ok_or(JournalError::InvalidPath(path))
}
