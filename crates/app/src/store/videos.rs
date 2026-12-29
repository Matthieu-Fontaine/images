//! What is known about videos besides their content: date, duration, thumbnail.

use photo_core::inventory::FileStamp;
use photo_core::recorded_date::RecordedDate;
use photo_core::relative_path::RelativePath;
use rusqlite::params;

use super::{Result, Store, StoreError, stored_path};

/// A video FFmpeg has not looked at yet.
#[derive(Debug)]
pub struct UncheckedVideo {
    pub id: i64,
    pub path: RelativePath,
    pub stamp: FileStamp,
    pub hash: blake3::Hash,
}

/// All unknown for a video FFmpeg cannot read.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct VideoDetails {
    pub recorded: Option<RecordedDate>,
    pub duration_ms: Option<i64>,
    pub has_thumbnail: bool,
}

impl Store {
    /// Folder by folder, to spare hard disks.
    pub fn unchecked_videos(&self, root: &str) -> Result<Vec<UncheckedVideo>> {
        let mut statement = self.connection.prepare(
            "SELECT id, path, size, modified_ns, hash FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND kind = 'video' AND details_checked = 0 AND status = 'done' AND missing = 0
             ORDER BY path",
        )?;
        let rows = statement.query_map([root], |row| {
            let stamp = FileStamp {
                // SQLite integers are signed; this conversion loses nothing.
                size: row.get::<_, i64>(2)?.cast_unsigned(),
                modified_ns: row.get(3)?,
            };
            Ok((row.get(0)?, row.get(1)?, stamp, row.get::<_, String>(4)?))
        })?;
        rows.map(|row| {
            let (id, path, stamp, hash) = row?;
            Ok(UncheckedVideo {
                id,
                path: stored_path(path)?,
                stamp,
                hash: blake3::Hash::from_hex(&hash).map_err(|_| StoreError::InvalidHash(hash))?,
            })
        })
        .collect()
    }

    /// Without a recorded date, the video keeps that of its file.
    pub fn save_video_details(&self, id: i64, details: &VideoDetails) -> Result<()> {
        let (local, utc) = match &details.recorded {
            Some(RecordedDate::Local(date)) => (Some(date.as_str()), None),
            Some(RecordedDate::Utc(date)) => (None, Some(date.as_str())),
            None => (None, None),
        };
        self.connection
            .prepare_cached(
                "UPDATE photo SET
                     details_checked = 1,
                     duration_ms = ?2,
                     has_thumbnail = ?3,
                     taken_at = coalesce(
                         ?4, strftime('%Y-%m-%dT%H:%M:%S', ?5, 'localtime'), taken_at),
                     taken_at_source = iif(coalesce(?4, ?5) IS NULL, taken_at_source, 'video')
                 WHERE id = ?1",
            )?
            .execute(params![
                id,
                details.duration_ms,
                details.has_thumbnail,
                local,
                utc
            ])?;
        Ok(())
    }
}
