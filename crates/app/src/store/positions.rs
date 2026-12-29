//! Where photos were taken.

use photo_core::position::Position;
use photo_core::relative_path::RelativePath;
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::{Result, Store, stored_path};

/// A photo whose position has never been looked for.
#[derive(Debug)]
pub struct UncheckedPhoto {
    pub id: i64,
    pub path: RelativePath,
    /// The processing is about to read it whole.
    pub pending: bool,
}

/// A photo on the map. The rest is asked for when the user opens it, so that
/// the whole library can be sent at once.
#[derive(Debug, PartialEq, Serialize)]
pub struct MapPhoto {
    pub id: i64,
    /// Names the thumbnail.
    pub hash: String,
    /// In decimal degrees, as is the longitude.
    pub latitude: f64,
    pub longitude: f64,
}

/// Where a photo was taken, in decimal degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Place {
    pub latitude: f64,
    pub longitude: f64,
}

/// Numbers of photos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PositionCounts {
    /// Photos with a position, displayed already or once they are read.
    pub located: u32,
    /// Photos with a position too, but that the application cannot display:
    /// HEIC, or damaged.
    pub located_hidden: u32,
    /// Photos whose position has not been looked for, or whose file could not
    /// be read.
    pub unchecked: u32,
}

impl Store {
    /// Folder by folder, to spare hard disks.
    pub fn unchecked_positions(&self, root: &str) -> Result<Vec<UncheckedPhoto>> {
        let mut statement = self.connection.prepare(
            "SELECT id, path, status = 'pending' FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND kind = 'photo' AND position_checked = 0 AND missing = 0
             ORDER BY path",
        )?;
        let rows =
            statement.query_map([root], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        rows.map(|row| {
            let (id, path, pending) = row?;
            Ok(UncheckedPhoto {
                id,
                path: stored_path(path)?,
                pending,
            })
        })
        .collect()
    }

    /// `None` is an answer too: the photo has no position.
    pub fn save_position(&self, id: i64, position: Option<Position>) -> Result<()> {
        self.connection
            .prepare_cached(
                "UPDATE photo SET latitude = ?2, longitude = ?3, position_checked = 1
                 WHERE id = ?1",
            )?
            .execute(params![
                id,
                position.map(Position::latitude),
                position.map(Position::longitude)
            ])?;
        Ok(())
    }

    /// Photos that have a position and can be displayed.
    pub fn map_photos(&self, root: &str) -> Result<Vec<MapPhoto>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT id, hash, latitude, longitude FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND latitude IS NOT NULL AND status = 'done' AND missing = 0",
        )?;
        let rows = statement.query_map([root], |row| {
            Ok(MapPhoto {
                id: row.get(0)?,
                hash: row.get(1)?,
                latitude: row.get(2)?,
                longitude: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Place of the photo with this content, if it is on the map.
    pub fn place_taken(&self, root: &str, hash: &blake3::Hash) -> Result<Option<Place>> {
        // Identical copies have the same position, but the search may not have
        // reached all of them.
        Ok(self
            .connection
            .prepare_cached(
                "SELECT latitude, longitude FROM photo
                 WHERE library_id = (SELECT id FROM library WHERE root = ?1) AND hash = ?2
                   AND latitude IS NOT NULL AND status = 'done' AND missing = 0
                 LIMIT 1",
            )?
            .query_row([root, hash.to_hex().as_str()], |row| {
                Ok(Place {
                    latitude: row.get(0)?,
                    longitude: row.get(1)?,
                })
            })
            .optional()?)
    }

    pub fn position_counts(&self, root: &str) -> Result<PositionCounts> {
        // The extension is only a guess until the photo is read: files are
        // sometimes HEIC under a JPEG name, or the opposite.
        let (located, located_hidden) = self
            .connection
            .prepare_cached(
                "SELECT count(*) FILTER (WHERE status = 'done' OR (status = 'pending' AND NOT heic)),
                        count(*) FILTER (WHERE status = 'failed' OR (status = 'pending' AND heic))
                 FROM (SELECT status, path LIKE '%.heic' OR path LIKE '%.heif' AS heic
                       FROM photo
                       WHERE library_id = (SELECT id FROM library WHERE root = ?1)
                         AND latitude IS NOT NULL AND missing = 0)",
            )?
            .query_row([root], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let unchecked = self
            .connection
            .prepare_cached(
                "SELECT count(*) FROM photo
                 WHERE library_id = (SELECT id FROM library WHERE root = ?1)
                   AND kind = 'photo' AND position_checked = 0 AND missing = 0",
            )?
            .query_row([root], |row| row.get(0))?;
        Ok(PositionCounts {
            located,
            located_hidden,
            unchecked,
        })
    }
}
