//! What the interface reads from the index: photos and videos, together.

use photo_core::inventory::FileStamp;
use photo_core::media_kind::MediaKind;
use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;

use super::{PhotoPlace, Result, Store, kind_name, stored_path};

/// A photo or a video as shown in the gallery.
#[derive(Debug, Serialize)]
pub struct GalleryPhoto {
    pub id: i64,
    /// Relative to the library root.
    pub path: String,
    pub is_video: bool,
    /// Names the thumbnail.
    pub hash: String,
    /// `YYYY-MM-DDTHH:MM:SS`, local time.
    pub taken_at: String,
    /// The camera recorded no date: this one comes from the file.
    pub date_is_estimated: bool,
    /// Unknown for a video: the browser finds it by itself.
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub incomplete: bool,
    /// Only for a video, if FFmpeg could tell.
    pub duration_ms: Option<i64>,
    pub has_thumbnail: bool,
}

/// Files of one kind present on the disk, by what became of them.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct FileCounts {
    /// Read, and usable by the application.
    pub ready: u32,
    /// Waiting to be read by the scan.
    pub unread: u32,
    /// Read, but damaged or in a format that is not supported.
    pub failed: u32,
}

/// A folder, with the numbers of files directly in it.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct FolderGroup {
    /// Path of the folder.
    pub key: String,
    /// Photos and videos that can be shown.
    pub count: u32,
    /// Those found on the disk, which the scan has not read yet.
    pub unread: u32,
    /// Videos among all of them, read or not.
    pub videos: u32,
}

/// A week, with the number of photos and videos in it.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Group {
    /// Date of the Monday.
    pub key: String,
    pub count: u32,
    /// Videos among them.
    pub videos: u32,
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

    /// Photos, then videos.
    pub fn file_counts(&self, root: &str) -> Result<(FileCounts, FileCounts)> {
        let mut statement = self.connection.prepare_cached(
            "SELECT kind = 'video', status, count(*) FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1) AND missing = 0
             GROUP BY kind, status",
        )?;
        let mut rows = statement.query([root])?;
        let (mut photos, mut videos) = (FileCounts::default(), FileCounts::default());
        while let Some(row) = rows.next()? {
            let counts = if row.get(0)? {
                &mut videos
            } else {
                &mut photos
            };
            let count = row.get(2)?;
            match row.get::<_, String>(1)?.as_str() {
                "done" => counts.ready = count,
                "failed" => counts.failed = count,
                _ => counts.unread = count,
            }
        }
        Ok((photos, videos))
    }

    /// Weeks that contain photos or videos, most recent first.
    pub fn weeks(&self, root: &str) -> Result<Vec<Group>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT week, count(*), count(*) FILTER (WHERE kind = 'video') FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND status = 'done' AND missing = 0
             GROUP BY week ORDER BY week DESC",
        )?;
        let rows = statement.query_map([root], |row| {
            Ok(Group {
                key: row.get(0)?,
                count: row.get(1)?,
                videos: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Folders that directly contain photos or videos, read or not, in
    /// alphabetical order.
    /// Those not read yet count too: a first scan lasts long, and a folder that
    /// is absent until its turn comes looks forgotten.
    pub fn folders(&self, root: &str) -> Result<Vec<FolderGroup>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT folder,
                    count(*) FILTER (WHERE status = 'done'),
                    count(*) FILTER (WHERE status = 'pending'),
                    count(*) FILTER (WHERE kind = 'video')
             FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND status IN ('done', 'pending') AND missing = 0
             GROUP BY folder ORDER BY folder",
        )?;
        let rows = statement.query_map([root], |row| {
            Ok(FolderGroup {
                key: row.get(0)?,
                count: row.get(1)?,
                unread: row.get(2)?,
                videos: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Photos and videos of the week starting on this Monday, most recent first.
    pub fn photos_of_week(&self, root: &str, monday: &str) -> Result<Vec<GalleryPhoto>> {
        self.photos(
            "SELECT id, path, kind, hash, taken_at, taken_at_source, width, height, incomplete,
                    duration_ms, has_thumbnail
             FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND status = 'done' AND missing = 0 AND week = ?2
             ORDER BY taken_at DESC, path",
            root,
            monday,
        )
    }

    /// Photos and videos directly in this folder, most recent first.
    pub fn photos_of_folder(&self, root: &str, folder: &str) -> Result<Vec<GalleryPhoto>> {
        self.photos(
            "SELECT id, path, kind, hash, taken_at, taken_at_source, width, height, incomplete,
                    duration_ms, has_thumbnail
             FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND status = 'done' AND missing = 0 AND folder = ?2
             ORDER BY taken_at DESC, path",
            root,
            folder,
        )
    }

    /// These photos, most recent first, without those no longer displayed.
    pub fn photos_by_id(&self, root: &str, ids: &[i64]) -> Result<Vec<GalleryPhoto>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT id, path, kind, hash, taken_at, taken_at_source, width, height, incomplete,
                    duration_ms, has_thumbnail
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

    /// Where to find a file of this kind with this content. Identical copies are
    /// equivalent.
    pub fn place_of(
        &self,
        root: &str,
        kind: MediaKind,
        hash: &blake3::Hash,
    ) -> Result<Option<PhotoPlace>> {
        let row = self
            .connection
            .prepare_cached(
                "SELECT id, path, size, modified_ns FROM photo
                 WHERE library_id = (SELECT id FROM library WHERE root = ?1)
                   AND hash = ?2 AND kind = ?3 AND status = 'done' AND missing = 0
                 LIMIT 1",
            )?
            .query_row([root, hash.to_hex().as_str(), kind_name(kind)], |row| {
                let stamp = FileStamp {
                    // SQLite integers are signed; this conversion loses nothing.
                    size: row.get::<_, i64>(2)?.cast_unsigned(),
                    modified_ns: row.get(3)?,
                };
                Ok((row.get(0)?, row.get(1)?, stamp))
            })
            .optional()?;
        row.map(|(id, path, stamp)| {
            Ok(PhotoPlace {
                id,
                path: stored_path(path)?,
                stamp,
            })
        })
        .transpose()
    }

    fn photos(&self, sql: &str, root: &str, key: &str) -> Result<Vec<GalleryPhoto>> {
        let mut statement = self.connection.prepare_cached(sql)?;
        let rows = statement.query_map(params![root, key], gallery_photo)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn gallery_photo(row: &Row) -> rusqlite::Result<GalleryPhoto> {
    let is_video = row.get::<_, String>("kind")? == "video";
    Ok(GalleryPhoto {
        id: row.get("id")?,
        path: row.get("path")?,
        is_video,
        hash: row.get("hash")?,
        taken_at: row.get("taken_at")?,
        date_is_estimated: row.get::<_, String>("taken_at_source")? == "file",
        width: row.get("width")?,
        height: row.get("height")?,
        incomplete: row.get("incomplete")?,
        duration_ms: row.get("duration_ms")?,
        // A photo without a thumbnail is a problem, and is not in the gallery.
        has_thumbnail: !is_video || row.get("has_thumbnail")?,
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
            videos: 0,
        }
    }

    fn folder(key: &str, count: u32, unread: u32) -> FolderGroup {
        FolderGroup {
            key: key.to_owned(),
            count,
            unread,
            videos: 0,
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
                folder("", 1, 0),
                folder("Été 2019", 2, 0),
                folder("Été 2019/plage", 1, 0)
            ]
        );
        let photos = fixture.store.photos_of_folder(&root, "Été 2019").unwrap();
        assert_eq!(photos.len(), 2);
        assert_eq!(fixture.store.file_counts(&root).unwrap().0.ready, 4);
    }

    #[test]
    fn folders_appear_before_their_photos_are_read() {
        let date = "2019:07:14 12:00:00";
        let (mut fixture, root) = scanned(&[("Famille/a.jpg", date)]);
        let folders = |fixture: &Fixture| fixture.store.folders(&root).unwrap();
        for (index, path) in ["Famille/b.jpg", "Papa/c.jpg", "Papa/d.jpg"]
            .iter()
            .enumerate()
        {
            let photo = TestPhoto::new(40 + index as u32, 20).jpeg();
            fixture.library.write(path, &photo);
        }
        fixture.library.write("Abîmé/e.jpg", b"not a photo");
        // Without the reading that follows, as at the start of a scan.
        fixture.inventory().unwrap();
        let found = [
            folder("Abîmé", 0, 1),
            folder("Famille", 1, 1),
            folder("Papa", 0, 2),
        ];
        assert_eq!(folders(&fixture), found);

        // Once read, a photo that cannot be shown is a problem, not a wait.
        fixture.scan();
        let read = [folder("Famille", 2, 0), folder("Papa", 2, 0)];
        assert_eq!(folders(&fixture), read);

        fixture.library.rename("Papa/c.jpg", "Papa/c.away");
        fixture.inventory().unwrap();
        assert_eq!(folders(&fixture)[1], folder("Papa", 1, 0));
    }

    #[test]
    fn videos_are_shown_among_the_photos() {
        let (mut fixture, root) = scanned(&[("Papa/a.jpg", "2019:07:16 12:00:00")]);
        fixture.library.write("Papa/film.mp4", b"video");
        // 17 July 2019, the day after the photo.
        fixture.library.set_modified("Papa/film.mp4", 1_563_364_800);
        fixture.inventory().unwrap();
        let folder = |count, unread| FolderGroup {
            videos: 1,
            ..folder("Papa", count, unread)
        };
        assert_eq!(fixture.store.folders(&root).unwrap(), [folder(1, 1)]);

        fixture.scan();
        assert_eq!(fixture.store.folders(&root).unwrap(), [folder(2, 0)]);
        let week = Group {
            videos: 1,
            ..group("2019-07-15", 2)
        };
        assert_eq!(fixture.store.weeks(&root).unwrap(), [week]);
        let shown = |photos: Vec<GalleryPhoto>| -> Vec<_> {
            photos
                .into_iter()
                .map(|photo| (photo.path, photo.is_video, photo.date_is_estimated))
                .collect()
        };
        let expected = [
            ("Papa/film.mp4".to_owned(), true, true),
            ("Papa/a.jpg".to_owned(), false, false),
        ];
        let by_week = fixture.store.photos_of_week(&root, "2019-07-15").unwrap();
        assert_eq!(shown(by_week), expected);
        let by_folder = fixture.store.photos_of_folder(&root, "Papa").unwrap();
        assert_eq!(shown(by_folder), expected);
    }

    #[test]
    fn photos_and_videos_are_counted_apart_by_state() {
        let counts = |ready, unread, failed| FileCounts {
            ready,
            unread,
            failed,
        };
        let date = "2019:07:14 12:00:00";
        let (mut fixture, root) = scanned(&[("a.jpg", date), ("b.jpg", date)]);
        fixture.library.write("broken.jpg", b"not a photo");
        fixture.library.write("a.mp4", b"video");
        fixture.library.write("empty.mp4", b"");
        fixture.inventory().unwrap();
        assert_eq!(
            fixture.store.file_counts(&root).unwrap(),
            (counts(2, 1, 0), counts(0, 2, 0))
        );

        fixture.scan();
        // A file that is no longer there is not part of the total.
        fixture.library.rename("b.jpg", "b.away");
        fixture.inventory().unwrap();
        assert_eq!(
            fixture.store.file_counts(&root).unwrap(),
            (counts(1, 0, 1), counts(1, 0, 1))
        );
    }

    #[test]
    fn missing_photos_are_not_shown() {
        let date = "2019:07:14 12:00:00";
        let (mut fixture, root) = scanned(&[("a.jpg", date), ("b.jpg", date)]);
        fixture.library.rename("b.jpg", "b.away");
        fixture.scan();
        assert_eq!(fixture.store.file_counts(&root).unwrap().0.ready, 1);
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
