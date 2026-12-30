//! The imports of the history, which cannot be undone.

use rusqlite::params;
use serde::Serialize;

use super::{History, Result};
use crate::history::PAGE;

/// One import, as shown in the history.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct PastImport {
    pub id: i64,
    /// UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub started_at: String,
    /// Where the files went, relative to the library.
    pub folder: String,
    pub copied: u32,
    pub refused: u32,
    /// An interruption that could not be checked yet.
    pub uncertain: u32,
}

/// One file of an import.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ImportedFile {
    /// Whole path, at the time of the import.
    pub source: String,
    pub destination: String,
    /// See the journal: `planned`, `copied` or `refused`.
    pub state: String,
    pub reason: Option<String>,
}

impl History {
    /// Latest imports first; `before` gives the following page.
    pub fn imports(&self, before: Option<i64>) -> Result<Vec<PastImport>> {
        let mut statement = self.connection.prepare(
            "SELECT i.id, started_at, folder,
                    count(*) FILTER (WHERE state = 'copied') AS copied,
                    count(*) FILTER (WHERE state = 'refused') AS refused,
                    count(*) FILTER (WHERE state = 'planned') AS uncertain
             FROM import AS i JOIN import_file AS f ON f.import_id = i.id
             WHERE ?1 IS NULL OR i.id < ?1
             GROUP BY i.id ORDER BY i.id DESC LIMIT ?2",
        )?;
        let rows = statement.query_map(params![before, PAGE], |row| {
            Ok(PastImport {
                id: row.get("id")?,
                started_at: row.get("started_at")?,
                folder: row.get("folder")?,
                copied: row.get("copied")?,
                refused: row.get("refused")?,
                uncertain: row.get("uncertain")?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn imported_files(&self, import: i64) -> Result<Vec<ImportedFile>> {
        let mut statement = self.connection.prepare(
            "SELECT source, destination, state, reason FROM import_file
             WHERE import_id = ?1 ORDER BY id",
        )?;
        let rows = statement.query_map([import], |row| {
            Ok(ImportedFile {
                source: row.get("source")?,
                destination: row.get("destination")?,
                state: row.get("state")?,
                reason: row.get("reason")?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
