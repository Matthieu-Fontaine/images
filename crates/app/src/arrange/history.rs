//! Reads the journal: what was moved or imported, and what can still be undone.

mod imports;

use std::path::Path;

use photo_core::relative_path::RelativePath;
use rusqlite::{Connection, OpenFlags, Row, params};
use serde::Serialize;

use super::journal::{self, Journal, JournalError, stored_path};

pub use imports::{ImportedFile, PastImport};

type Result<T> = std::result::Result<T, JournalError>;

/// Number of events sent at once.
const PAGE: u32 = 20;

/// Whether a later operation has brought back the photo of relocation `r`.
const IS_UNDONE: &str =
    "EXISTS (SELECT 1 FROM relocation AS back WHERE back.undoes = r.id AND back.state = 'moved')";

/// One request of the user, as shown in the history.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Operation {
    pub id: i64,
    /// UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub started_at: String,
    /// The operation this one goes back on.
    pub undoes: Option<i64>,
    /// `None` if the photos came from several folders.
    pub source: Option<String>,
    pub destination: Option<String>,
    pub moved: u32,
    /// Among those that moved.
    pub undone: u32,
    pub refused: u32,
    /// An interruption left no way to know, or it could not be checked yet.
    pub uncertain: u32,
}

/// One line of the history.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    Move(Operation),
    Import(PastImport),
}

/// The last move and the last import of the previous page: they are numbered
/// apart. `None` if that page had none, and for the first page.
#[derive(Debug, Clone, Copy, Default)]
pub struct Cursor {
    pub operation: Option<i64>,
    pub import: Option<i64>,
}

/// One photo of an operation.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub source: String,
    pub destination: String,
    /// See the journal: `planned`, `moved`, `refused` or `uncertain`.
    pub state: String,
    pub reason: Option<String>,
    pub undone: bool,
}

/// A photo that an operation moved, and that has not come back.
#[derive(Debug, PartialEq, Eq)]
pub struct Undoable {
    pub relocation: i64,
    /// Where the operation left the photo.
    pub current: RelativePath,
    pub original: RelativePath,
    /// Another operation has moved it further since.
    pub moved_again: bool,
}

/// Unlike [`Journal`], several can be open at once.
pub struct History {
    connection: Connection,
}

impl History {
    /// `None` if nothing was ever moved or imported in this library.
    pub fn open(root: &Path) -> Result<Option<Self>> {
        let path = journal::path(root);
        if !path.try_exists().map_err(JournalError::Folder)? {
            return Ok(None);
        }
        // Write access is only for SQLite, to repair the journal after a crash.
        // Without CREATE, a journal that has just disappeared is an error.
        let open = || Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_WRITE);
        let mut connection = open()?;
        if journal::is_outdated(&connection)? {
            drop(connection);
            // Opening the journal for writing updates its format.
            drop(Journal::open(root)?);
            connection = open()?;
        }
        Ok(Some(Self { connection }))
    }

    /// Moves and imports together, latest first.
    pub fn events(&self, before: Cursor) -> Result<Vec<Event>> {
        let mut operations = self.operations(before.operation)?.into_iter().peekable();
        let mut imports = self.imports(before.import)?.into_iter().peekable();
        // Each list keeps its order, even if the clock of the computer has been
        // set back meanwhile: a page never skips nor repeats a line.
        let events = std::iter::from_fn(|| {
            let import_is_next = match (operations.peek(), imports.peek()) {
                (Some(operation), Some(import)) => import.started_at > operation.started_at,
                (None, _) => true,
                (_, None) => false,
            };
            if import_is_next {
                imports.next().map(Event::Import)
            } else {
                operations.next().map(Event::Move)
            }
        });
        Ok(events.take(PAGE as usize).collect())
    }

    /// Latest operations first; `before` gives the following page.
    pub fn operations(&self, before: Option<i64>) -> Result<Vec<Operation>> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT o.id, o.started_at, o.undoes,
                    iif(min(source_folder) = max(source_folder),
                        min(source_folder), NULL) AS source,
                    iif(min(destination_folder) = max(destination_folder),
                        min(destination_folder), NULL) AS destination,
                    count(*) FILTER (WHERE state = 'moved') AS moved,
                    count(*) FILTER (WHERE state = 'moved' AND {IS_UNDONE}) AS undone,
                    count(*) FILTER (WHERE state = 'refused') AS refused,
                    count(*) FILTER (WHERE state IN ('planned', 'uncertain')) AS uncertain
             FROM operation AS o JOIN relocation AS r ON r.operation_id = o.id
             WHERE ?1 IS NULL OR o.id < ?1
             GROUP BY o.id ORDER BY o.id DESC LIMIT ?2"
        ))?;
        let rows = statement.query_map(params![before, PAGE], operation)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn entries(&self, operation: i64) -> Result<Vec<Entry>> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT source, destination, state, reason, state = 'moved' AND {IS_UNDONE} AS undone
             FROM relocation AS r WHERE operation_id = ?1 ORDER BY id"
        ))?;
        let rows = statement.query_map([operation], |row| {
            Ok(Entry {
                source: row.get("source")?,
                destination: row.get("destination")?,
                state: row.get("state")?,
                reason: row.get("reason")?,
                undone: row.get("undone")?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Empty for an operation that is itself an undo: to go forward again, the
    /// user moves the photos again.
    pub fn undoable(&self, operation: i64) -> Result<Vec<Undoable>> {
        // Latest first, so that a photo that took the place of another leaves it
        // before the other comes back.
        let mut statement = self.connection.prepare(&format!(
            "SELECT id, source, destination,
                    EXISTS (
                        SELECT 1 FROM relocation AS later
                        WHERE later.source = r.destination AND later.id > r.id
                          AND later.state = 'moved' AND later.undoes IS NULL
                          AND NOT EXISTS (SELECT 1 FROM relocation AS back
                                          WHERE back.undoes = later.id AND back.state = 'moved')
                    ) AS moved_again
             FROM relocation AS r
             WHERE operation_id = ?1 AND state = 'moved' AND undoes IS NULL AND NOT {IS_UNDONE}
             ORDER BY id DESC"
        ))?;
        let mut rows = statement.query([operation])?;
        let mut undoable = Vec::new();
        while let Some(row) = rows.next()? {
            undoable.push(Undoable {
                relocation: row.get("id")?,
                current: stored_path(row.get("destination")?)?,
                original: stored_path(row.get("source")?)?,
                moved_again: row.get("moved_again")?,
            });
        }
        Ok(undoable)
    }
}

fn operation(row: &Row) -> rusqlite::Result<Operation> {
    Ok(Operation {
        id: row.get("id")?,
        started_at: row.get("started_at")?,
        undoes: row.get("undoes")?,
        source: row.get("source")?,
        destination: row.get("destination")?,
        moved: row.get("moved")?,
        undone: row.get("undone")?,
        refused: row.get("refused")?,
        uncertain: row.get("uncertain")?,
    })
}
