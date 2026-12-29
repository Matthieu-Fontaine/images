//! The part of the journal about imports.

use photo_core::inventory::FileStamp;
use photo_core::relative_path::RelativePath;
use rusqlite::params;

use super::{Journal, Result, stored_path};

/// A file to copy, as written in the journal before starting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedCopy {
    /// Whole path, for the user.
    pub source: String,
    pub destination: RelativePath,
    /// Of the source.
    pub stamp: FileStamp,
}

/// An import written in the journal, and its files in the order given.
#[derive(Debug)]
pub struct ImportPlan {
    pub import: i64,
    pub ids: Vec<i64>,
}

impl Journal {
    /// "Import 2026-12-29 14h05", in local time. Windows forbids ":" in names.
    pub fn import_folder_name(&self) -> Result<String> {
        Ok(self.connection.query_row(
            "SELECT strftime('Import %Y-%m-%d %Hh%M', 'now', 'localtime')",
            [],
            |row| row.get(0),
        )?)
    }

    /// Writes down what is about to be copied, all at once.
    pub fn plan_import(
        &mut self,
        folder: &RelativePath,
        copies: &[PlannedCopy],
    ) -> Result<ImportPlan> {
        let transaction = self.connection.transaction()?;
        transaction.execute(
            "INSERT INTO import (started_at, folder)
             VALUES (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'), ?1)",
            [folder.as_str()],
        )?;
        let import = transaction.last_insert_rowid();
        let ids = {
            let mut statement = transaction.prepare(
                "INSERT INTO import_file (import_id, source, destination, size, modified_ns)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            copies
                .iter()
                .map(|copy| {
                    statement.insert(params![
                        import,
                        copy.source,
                        copy.destination.as_str(),
                        copy.stamp.size.cast_signed(),
                        copy.stamp.modified_ns
                    ])
                })
                .collect::<rusqlite::Result<_>>()?
        };
        transaction.commit()?;
        Ok(ImportPlan { import, ids })
    }

    /// Records how one copy ended: `Err` gives the reason why it was not made.
    pub fn settle_copy(&self, id: i64, result: std::result::Result<(), &str>) -> Result<()> {
        let (state, reason) = match result {
            Ok(()) => ("copied", None),
            Err(reason) => ("refused", Some(reason)),
        };
        self.connection
            .prepare_cached(
                "UPDATE import_file
                 SET state = ?2, reason = ?3, settled_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                 WHERE id = ?1",
            )?
            .execute(params![id, state, reason])?;
        Ok(())
    }

    /// Same, for all the files an import stopped before.
    pub fn settle_remaining_copies(&self, import: i64, reason: &str) -> Result<()> {
        self.connection.execute(
            "UPDATE import_file
             SET state = 'refused', reason = ?2,
                 settled_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE import_id = ?1 AND state = 'planned'",
            params![import, reason],
        )?;
        Ok(())
    }

    /// Copies left without a result by an interruption.
    pub fn planned_copies(&self) -> Result<Vec<(i64, PlannedCopy)>> {
        let mut statement = self.connection.prepare(
            "SELECT id, source, destination, size, modified_ns FROM import_file
             WHERE state = 'planned' ORDER BY id",
        )?;
        let mut rows = statement.query([])?;
        let mut planned = Vec::new();
        while let Some(row) = rows.next()? {
            let copy = PlannedCopy {
                source: row.get(1)?,
                destination: stored_path(row.get(2)?)?,
                stamp: FileStamp {
                    // SQLite integers are signed; this conversion loses nothing.
                    size: row.get::<_, i64>(3)?.cast_unsigned(),
                    modified_ns: row.get(4)?,
                },
            };
            planned.push((row.get(0)?, copy));
        }
        Ok(planned)
    }

    /// State and reason of every file of every import, in order.
    #[cfg(test)]
    pub fn copy_states(&self) -> Vec<(String, Option<String>)> {
        let mut statement = self
            .connection
            .prepare("SELECT state, reason FROM import_file ORDER BY id")
            .unwrap();
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
        rows.unwrap().collect::<rusqlite::Result<_>>().unwrap()
    }
}
