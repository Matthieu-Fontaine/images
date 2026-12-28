//! What the interface reads from the index. Only photos for now: the gallery
//! cannot show videos yet.

use photo_core::relative_path::RelativePath;
use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;

use super::{Result, Store, stored_path};

/// A photo as shown in the gallery.
#[derive(Debug, Serialize)]
pub struct GalleryPhoto {
    pub id: i64,
    /// Relative to the library root.
    pub path: String,
    /// Names the thumbnail.
    pub hash: String,
    /// `YYYY-MM-DDTHH:MM:SS`, local time.
    pub taken_at: String,
    /// The camera recorded no date: this one comes from the file.
    pub date_is_estimated: bool,
    pub width: u32,
    pub height: u32,
    pub incomplete: bool,
}

/// A week or a folder, with the number of photos directly in it.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Group {
    /// Date of the Monday, or path of the folder.
    pub key: String,
    pub count: u32,
}

impl Store {
    /// Remembers which library the interface shows, even before its first scan.
    pub fn select_library(&mut self, root: &str) -> Result<()> {
        let transaction = self.connection.transaction()?;
        transaction.execute(
            "INSERT INTO library (root, scan_number) VALUES (?1, 0) ON CONFLICT (root) DO NOTHING",
            [root],
        )?;
        transaction.execute("UPDATE library SET selected = (root = ?1)", [root])?;
        Ok(transaction.commit()?)
    }

    /// Root of the selected library.
    pub fn selected_library(&self) -> Result<Option<String>> {
        Ok(self
            .connection
            .query_row("SELECT root FROM library WHERE selected = 1", [], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub fn gallery_count(&self, root: &str) -> Result<u32> {
        Ok(self.connection.query_row(
            "SELECT count(*) FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND kind = 'photo' AND status = 'done' AND missing = 0",
            [root],
            |row| row.get(0),
        )?)
    }

    /// Videos whose content is known.
    pub fn video_count(&self, root: &str) -> Result<u32> {
        Ok(self.connection.query_row(
            "SELECT count(*) FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND kind = 'video' AND status = 'done' AND missing = 0",
            [root],
            |row| row.get(0),
        )?)
    }

    /// Weeks that contain photos, most recent first.
    pub fn weeks(&self, root: &str) -> Result<Vec<Group>> {
        self.groups(
            "SELECT week, count(*) FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND kind = 'photo' AND status = 'done' AND missing = 0
             GROUP BY week ORDER BY week DESC",
            root,
        )
    }

    /// Folders that directly contain photos, in alphabetical order.
    pub fn folders(&self, root: &str) -> Result<Vec<Group>> {
        self.groups(
            "SELECT folder, count(*) FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND kind = 'photo' AND status = 'done' AND missing = 0
             GROUP BY folder ORDER BY folder",
            root,
        )
    }

    fn groups(&self, sql: &str, root: &str) -> Result<Vec<Group>> {
        let mut statement = self.connection.prepare_cached(sql)?;
        let rows = statement.query_map([root], |row| {
            Ok(Group {
                key: row.get(0)?,
                count: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Photos of the week starting on this Monday, most recent first.
    pub fn photos_of_week(&self, root: &str, monday: &str) -> Result<Vec<GalleryPhoto>> {
        self.photos(
            "SELECT id, path, hash, taken_at, taken_at_source, width, height, incomplete
             FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND kind = 'photo' AND status = 'done' AND missing = 0 AND week = ?2
             ORDER BY taken_at DESC, path",
            root,
            monday,
        )
    }

    /// Photos directly in this folder, most recent first.
    pub fn photos_of_folder(&self, root: &str, folder: &str) -> Result<Vec<GalleryPhoto>> {
        self.photos(
            "SELECT id, path, hash, taken_at, taken_at_source, width, height, incomplete
             FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND kind = 'photo' AND status = 'done' AND missing = 0 AND folder = ?2
             ORDER BY taken_at DESC, path",
            root,
            folder,
        )
    }

    /// These photos, most recent first, without those no longer displayed.
    pub fn photos_by_id(&self, root: &str, ids: &[i64]) -> Result<Vec<GalleryPhoto>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT id, path, hash, taken_at, taken_at_source, width, height, incomplete
             FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND kind = 'photo' AND status = 'done' AND missing = 0 AND id = ?2",
        )?;
        let mut photos = Vec::new();
        for id in ids {
            photos.extend(
                statement
                    .query_row(params![root, id], gallery_photo)
                    .optional()?,
            );
        }
        photos.sort_by(|a, b| {
            b.taken_at
                .cmp(&a.taken_at)
                .then_with(|| a.path.cmp(&b.path))
        });
        Ok(photos)
    }

    /// Where to find a photo with this content. Identical copies are equivalent.
    pub fn path_of(&self, root: &str, hash: &blake3::Hash) -> Result<Option<RelativePath>> {
        self.connection
            .prepare_cached(
                "SELECT path FROM photo
                 WHERE library_id = (SELECT id FROM library WHERE root = ?1)
                   AND hash = ?2 AND kind = 'photo' AND status = 'done' AND missing = 0
                 LIMIT 1",
            )?
            .query_row([root, hash.to_hex().as_str()], |row| row.get(0))
            .optional()?
            .map(stored_path)
            .transpose()
    }

    fn photos(&self, sql: &str, root: &str, key: &str) -> Result<Vec<GalleryPhoto>> {
        let mut statement = self.connection.prepare_cached(sql)?;
        let rows = statement.query_map(params![root, key], gallery_photo)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn gallery_photo(row: &Row) -> rusqlite::Result<GalleryPhoto> {
    Ok(GalleryPhoto {
        id: row.get("id")?,
        path: row.get("path")?,
        hash: row.get("hash")?,
        taken_at: row.get("taken_at")?,
        date_is_estimated: row.get::<_, String>("taken_at_source")? == "file",
        width: row.get("width")?,
        height: row.get("height")?,
        incomplete: row.get("incomplete")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::tests::Fixture;
    use crate::test_support::TestPhoto;

    fn group(key: &str, count: u32) -> Group {
        Group {
            key: key.to_owned(),
            count,
        }
    }

    /// Photos taken at these dates, each at the given path.
    fn scanned(photos: &[(&str, &str)]) -> (Fixture, String) {
        let mut fixture = Fixture::new(&[]);
        for (index, (path, date)) in photos.iter().enumerate() {
            let content = TestPhoto::new(20 + index as u32, 20).taken(date).jpeg();
            fixture.library.write(path, &content);
        }
        fixture.scan();
        let root = fixture.location().root_name().to_owned();
        (fixture, root)
    }

    #[test]
    fn weeks_run_from_monday_to_sunday_even_across_years() {
        let (fixture, root) = scanned(&[
            ("sunday.jpg", "2019:07:14 23:59:59"),
            ("monday.jpg", "2019:07:15 00:00:00"),
            ("next-sunday.jpg", "2019:07:21 12:00:00"),
            ("new-year.jpg", "2020:01:01 00:00:00"),
        ]);
        assert_eq!(
            fixture.store.weeks(&root).unwrap(),
            [
                group("2019-12-30", 1),
                group("2019-07-15", 2),
                group("2019-07-08", 1)
            ]
        );
        let photos = fixture.store.photos_of_week(&root, "2019-07-15").unwrap();
        let paths: Vec<_> = photos.iter().map(|photo| photo.path.as_str()).collect();
        assert_eq!(paths, ["next-sunday.jpg", "monday.jpg"]);
    }

    #[test]
    fn folders_follow_the_paths() {
        let date = "2019:07:14 12:00:00";
        let (fixture, root) = scanned(&[
            ("root.jpg", date),
            ("Été 2019/a.jpg", date),
            ("Été 2019/b.jpg", date),
            ("Été 2019/plage/c.jpg", date),
        ]);
        assert_eq!(
            fixture.store.folders(&root).unwrap(),
            [
                group("", 1),
                group("Été 2019", 2),
                group("Été 2019/plage", 1)
            ]
        );
        let photos = fixture.store.photos_of_folder(&root, "Été 2019").unwrap();
        assert_eq!(photos.len(), 2);
        assert_eq!(fixture.store.gallery_count(&root).unwrap(), 4);
    }

    #[test]
    fn missing_photos_are_not_shown() {
        let date = "2019:07:14 12:00:00";
        let (mut fixture, root) = scanned(&[("a.jpg", date), ("b.jpg", date)]);
        fixture.library.rename("b.jpg", "b.away");
        fixture.scan();
        assert_eq!(fixture.store.gallery_count(&root).unwrap(), 1);
        assert_eq!(
            fixture.store.weeks(&root).unwrap(),
            [group("2019-07-08", 1)]
        );
    }

    #[test]
    fn only_one_library_is_selected_at_a_time() {
        let mut fixture = Fixture::new(&[]);
        assert_eq!(fixture.store.selected_library().unwrap(), None);
        for root in ["first", "second", "first"] {
            fixture.store.select_library(root).unwrap();
            let selected = fixture.store.selected_library().unwrap();
            assert_eq!(selected.as_deref(), Some(root));
        }
    }
}
