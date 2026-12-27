//! What moving photos needs from the index, and changes in it.

use photo_core::inventory::FileStamp;
use photo_core::relative_path::RelativePath;
use rusqlite::{OptionalExtension, params};

use super::{Result, Store, stored_path};

/// Where the index says a photo is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoPlace {
    pub id: i64,
    pub path: RelativePath,
    pub stamp: FileStamp,
}

impl Store {
    /// A photo the user can see. `None` if it is missing or not read yet.
    pub fn photo_place(&self, root: &str, id: i64) -> Result<Option<PhotoPlace>> {
        let row = self
            .connection
            .prepare_cached(
                "SELECT path, size, modified_ns FROM photo
                 WHERE id = ?2 AND library_id = (SELECT id FROM library WHERE root = ?1)
                   AND status = 'done' AND missing = 0",
            )?
            .query_row(params![root, id], |row| {
                let stamp = FileStamp {
                    // SQLite integers are signed; this conversion loses nothing.
                    size: row.get::<_, i64>(1)?.cast_unsigned(),
                    modified_ns: row.get(2)?,
                };
                Ok((row.get::<_, String>(0)?, stamp))
            })
            .optional()?;
        row.map(|(path, stamp)| {
            Ok(PhotoPlace {
                id,
                path: stored_path(path)?,
                stamp,
            })
        })
        .transpose()
    }

    /// Whatever photo is at this path, even one that could not be decoded: its
    /// user may still want it back where it was.
    pub fn photo_at(&self, root: &str, path: &RelativePath) -> Result<Option<PhotoPlace>> {
        Ok(self
            .connection
            .prepare_cached(
                "SELECT id, size, modified_ns FROM photo
                 WHERE path = ?2 AND library_id = (SELECT id FROM library WHERE root = ?1)
                   AND missing = 0",
            )?
            .query_row(params![root, path.as_str()], |row| {
                Ok(PhotoPlace {
                    id: row.get(0)?,
                    path: path.clone(),
                    stamp: FileStamp {
                        size: row.get::<_, i64>(1)?.cast_unsigned(),
                        modified_ns: row.get(2)?,
                    },
                })
            })
            .optional()?)
    }

    /// Gives photos the paths they have just been moved to, in the order of the
    /// moves. The photos keep their rows, and a new scan has nothing to do.
    pub fn save_moved(&self, root: &str, moved: &[(i64, RelativePath)]) -> Result<()> {
        let transaction = self.connection.unchecked_transaction()?;
        for (id, path) in moved {
            // The place was free on the disk, so a row that claims it is out of
            // date: its photo has been removed or moved since the last scan.
            self.connection
                .prepare_cached(
                    "DELETE FROM photo
                     WHERE path = ?2 AND id <> ?3
                       AND library_id = (SELECT id FROM library WHERE root = ?1)",
                )?
                .execute(params![root, path.as_str(), id])?;
            self.connection
                .prepare_cached("UPDATE photo SET path = ?2 WHERE id = ?1")?
                .execute(params![id, path.as_str()])?;
        }
        Ok(transaction.commit()?)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::scan::tests::Fixture;
    use crate::test_support::TestPhoto;

    fn path(text: &str) -> RelativePath {
        RelativePath::new(Path::new(text)).unwrap()
    }

    #[test]
    fn a_moved_photo_replaces_the_memory_of_a_missing_one() {
        let mut fixture = Fixture::new(&[]);
        for (index, name) in ["a.jpg", "x/a.jpg"].iter().enumerate() {
            let photo = TestPhoto::new(40 + index as u32, 30).jpeg();
            fixture.library.write(name, &photo);
        }
        fixture.scan();
        fixture.library.rename("x/a.jpg", "x/gone.away");
        fixture.scan();
        assert!(fixture.store.photo("x/a.jpg").missing);

        let root = fixture.location().root_name().to_owned();
        let id = fixture.store.photo("a.jpg").id;
        fixture.library.rename("a.jpg", "x/a.jpg");
        fixture
            .store
            .save_moved(&root, &[(id, path("x/a.jpg"))])
            .unwrap();

        let photo = fixture.store.photo("x/a.jpg");
        assert_eq!((photo.id, photo.missing), (id, false));
        assert_eq!(fixture.store.photo_count(), 1);
        let summary = fixture.scan();
        assert_eq!(summary.inventory.unchanged, 1);
        assert_eq!((summary.inventory.new, summary.processing.moved), (0, 0));
    }

    #[test]
    fn only_visible_photos_of_this_library_can_move() {
        let mut fixture = Fixture::new(&["broken.jpg"]);
        fixture
            .library
            .write("a.jpg", &TestPhoto::new(40, 30).jpeg());
        fixture.scan();
        let root = fixture.location().root_name().to_owned();
        let place = |root: &str, name: &str| {
            let id = fixture.store.photo(name).id;
            fixture.store.photo_place(root, id).unwrap()
        };
        assert_eq!(place(&root, "a.jpg").unwrap().path, path("a.jpg"));
        assert_eq!(place(&root, "broken.jpg"), None);
        assert_eq!(place("another library", "a.jpg"), None);
        assert_eq!(fixture.store.photo_place(&root, 999).unwrap(), None);
    }
}
