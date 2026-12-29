//! What an import needs from the index.

use std::collections::HashMap;

use photo_core::inventory::FileStamp;
use photo_core::relative_path::RelativePath;

use super::{Result, Store, StoreError, stored_path};

/// A file of the library, as a possible twin of a file to import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownFile {
    pub path: RelativePath,
    pub stamp: FileStamp,
    /// `None` until a scan has read the file.
    pub hash: Option<blake3::Hash>,
}

impl Store {
    /// Every file present in the library, by size, even those that could not be
    /// decoded: their content is known all the same.
    pub fn files_by_size(&self, root: &str) -> Result<HashMap<u64, Vec<KnownFile>>> {
        let mut statement = self.connection.prepare(
            "SELECT path, size, modified_ns, hash FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1) AND missing = 0
             ORDER BY path",
        )?;
        let rows = statement.query_map([root], |row| {
            let stamp = FileStamp {
                // SQLite integers are signed; this conversion loses nothing.
                size: row.get::<_, i64>(1)?.cast_unsigned(),
                modified_ns: row.get(2)?,
            };
            Ok((row.get(0)?, stamp, row.get::<_, Option<String>>(3)?))
        })?;
        let mut files: HashMap<u64, Vec<KnownFile>> = HashMap::new();
        for row in rows {
            let (path, stamp, hash) = row?;
            let hash = hash
                .map(|hash| {
                    blake3::Hash::from_hex(&hash).map_err(|_| StoreError::InvalidHash(hash))
                })
                .transpose()?;
            files.entry(stamp.size).or_default().push(KnownFile {
                path: stored_path(path)?,
                stamp,
                hash,
            });
        }
        Ok(files)
    }
}
