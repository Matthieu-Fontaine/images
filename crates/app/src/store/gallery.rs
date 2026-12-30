//! What the interface reads from the index: photos and videos, together.

use std::collections::HashMap;

use photo_core::inventory::FileStamp;
use photo_core::media_kind::MediaKind;
use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;

use super::{PhotoPlace, Result, Store, StoreError, kind_name, stored_path};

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
    /// As shown, once turned upright. Unknown for a video: the browser finds it
    /// by itself.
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
    /// Hash of the latest file with a thumbnail, to illustrate the folder.
    pub cover: Option<String>,
}

/// A week, with the number of photos and videos in it.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Group {
    /// Date of the Monday.
    pub key: String,
    pub count: u32,
    /// Videos among them.
    pub videos: u32,
    /// Width of each file for a height of 100, in the order of
    /// [`Store::photos_of_week`]; 0 for a video, whose shape is unknown. The
    /// interface needs them to place every photo before loading any.
    pub shapes: Vec<u32>,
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

    /// Bytes taken by the photos, then by the videos, read or not. Each copy counts.
    pub fn file_sizes(&self, root: &str) -> Result<(u64, u64)> {
        let sizes = self.connection.query_row(
            "SELECT coalesce(sum(size) FILTER (WHERE kind = 'photo'), 0),
                    coalesce(sum(size) FILTER (WHERE kind = 'video'), 0)
             FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1) AND missing = 0",
            [root],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        )?;
        // SQLite integers are signed; this conversion loses nothing.
        Ok((sizes.0.cast_unsigned(), sizes.1.cast_unsigned()))
    }

    /// Weeks that contain photos or videos, most recent first.
    pub fn weeks(&self, root: &str) -> Result<Vec<Group>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT week, kind = 'video', width, height FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND status = 'done' AND missing = 0
             ORDER BY week DESC, taken_at DESC, path",
        )?;
        let mut rows = statement.query([root])?;
        let mut weeks: Vec<Group> = Vec::new();
        while let Some(row) = rows.next()? {
            let week = row.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?;
            // The rows of one week follow one another.
            if weeks.last().is_none_or(|last| last.key != week) {
                weeks.push(Group {
                    key: week.to_owned(),
                    count: 0,
                    videos: 0,
                    shapes: Vec::new(),
                });
            }
            if let Some(last) = weeks.last_mut() {
                last.count += 1;
                last.videos += u32::from(row.get::<_, bool>(1)?);
                last.shapes.push(shape(row.get(2)?, row.get(3)?));
            }
        }
        Ok(weeks)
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
                    count(*) FILTER (WHERE kind = 'video'),
                    -- The date takes 19 characters: the greatest text is the
                    -- latest file, and what follows its date is its hash.
                    substr(max(taken_at || hash) FILTER (
                        WHERE status = 'done' AND (kind = 'photo' OR has_thumbnail)
                    ), 20)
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
                cover: row.get(4)?,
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
        sort_latest_first(&mut photos);
        Ok(photos)
    }

    /// Content of each photo the user can see, folder by folder to spare hard
    /// disks. Identical copies are given once.
    pub fn photo_contents(&self, root: &str) -> Result<Vec<blake3::Hash>> {
        let mut statement = self.connection.prepare(
            "SELECT hash FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND kind = 'photo' AND status = 'done' AND missing = 0
             GROUP BY hash ORDER BY min(path)",
        )?;
        let rows = statement.query_map([root], |row| row.get::<_, String>(0))?;
        rows.map(|hash| stored_hash(hash?)).collect()
    }

    /// Width and height of each photo the user can see, by content.
    pub fn photo_sizes(&self, root: &str) -> Result<HashMap<blake3::Hash, (u32, u32)>> {
        let mut statement = self.connection.prepare(
            "SELECT DISTINCT hash, coalesce(width, 0), coalesce(height, 0) FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND kind = 'photo' AND status = 'done' AND missing = 0",
        )?;
        let rows = statement.query_map([root], |row| {
            Ok((row.get::<_, String>(0)?, (row.get(1)?, row.get(2)?)))
        })?;
        rows.map(|row| {
            let (hash, size) = row?;
            Ok((stored_hash(hash)?, size))
        })
        .collect()
    }

    /// One photo for each of these contents still in the library, most recent
    /// first. Of identical copies, the first in the order of the paths.
    pub fn photos_by_content(
        &self,
        root: &str,
        contents: &[blake3::Hash],
    ) -> Result<Vec<GalleryPhoto>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT id, path, kind, hash, taken_at, taken_at_source, width, height, incomplete,
                    duration_ms, has_thumbnail
             FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND kind = 'photo' AND status = 'done' AND missing = 0 AND hash = ?2
             ORDER BY path LIMIT 1",
        )?;
        let mut photos = Vec::new();
        for content in contents {
            let content = content.to_hex();
            photos.extend(
                statement
                    .query_row([root, content.as_str()], gallery_photo)
                    .optional()?,
            );
        }
        sort_latest_first(&mut photos);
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

/// The same order as the other lists.
fn sort_latest_first(photos: &mut [GalleryPhoto]) {
    photos.sort_by(|a, b| {
        b.taken_at
            .cmp(&a.taken_at)
            .then_with(|| a.path.cmp(&b.path))
    });
}

fn stored_hash(hash: String) -> Result<blake3::Hash> {
    blake3::Hash::from_hex(&hash).map_err(|_| StoreError::InvalidHash(hash))
}

/// Width for a height of 100, or 0 if a side is unknown.
fn shape(width: Option<u32>, height: Option<u32>) -> u32 {
    match (width, height) {
        (Some(width), Some(height)) if height > 0 => {
            // At least 1, so that a very narrow photo is not taken for a video.
            (width.saturating_mul(100) / height).max(1)
        }
        _ => 0,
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
            shapes: Vec::new(),
        }
    }

    /// Weeks without the shapes, which have their own test.
    fn weeks(fixture: &Fixture, root: &str) -> Vec<Group> {
        let mut weeks = fixture.store.weeks(root).unwrap();
        for week in &mut weeks {
            assert_eq!(week.shapes.len(), week.count as usize);
            week.shapes.clear();
        }
        weeks
    }

    /// Folders without the covers, which have their own test.
    fn folders(fixture: &Fixture, root: &str) -> Vec<FolderGroup> {
        let mut folders = fixture.store.folders(root).unwrap();
        for folder in &mut folders {
            folder.cover = None;
        }
        folders
    }

    fn folder(key: &str, count: u32, unread: u32) -> FolderGroup {
        FolderGroup {
            key: key.to_owned(),
            count,
            unread,
            videos: 0,
            cover: None,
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
            weeks(&fixture, &root),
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
    fn weeks_give_the_shape_of_each_file_in_the_order_they_are_shown() {
        let mut fixture = Fixture::new(&[]);
        for (path, width, height, date) in [
            ("tall.jpg", 20, 40, "2019:07:15 08:00:00"),
            ("wide.jpg", 60, 40, "2019:07:16 08:00:00"),
        ] {
            let photo = TestPhoto::new(width, height).taken(date).jpeg();
            fixture.library.write(path, &photo);
        }
        fixture.library.write("film.mp4", b"video");
        // 17 July 2019, the day after the latest photo.
        fixture.library.set_modified("film.mp4", 1_563_364_800);
        fixture.scan();
        let root = fixture.location().root_name().to_owned();

        assert_eq!(fixture.store.weeks(&root).unwrap()[0].shapes, [0, 150, 50]);
        let photos = fixture.store.photos_of_week(&root, "2019-07-15").unwrap();
        let shapes: Vec<_> = photos
            .iter()
            .map(|photo| shape(photo.width, photo.height))
            .collect();
        assert_eq!(shapes, [0, 150, 50]);
    }

    #[test]
    fn a_shape_is_never_mistaken_for_an_unknown_one() {
        assert_eq!(shape(Some(4000), Some(3000)), 133);
        assert_eq!(shape(Some(1), Some(1000)), 1);
        assert_eq!(shape(Some(10), Some(0)), 0);
        assert_eq!(shape(None, None), 0);
    }

    #[test]
    fn a_folder_is_illustrated_by_its_latest_photo() {
        let (mut fixture, root) = scanned(&[
            ("Papa/old.jpg", "2019:07:14 12:00:00"),
            ("Papa/new.jpg", "2020:01:01 12:00:00"),
        ]);
        // Later than both, but it has no image to show.
        fixture.library.write("Papa/film.mp4", b"video");
        fixture.library.write("Films/film.mp4", b"another video");
        fixture.scan();
        let covers: Vec<_> = fixture
            .store
            .folders(&root)
            .unwrap()
            .into_iter()
            .map(|folder| folder.cover)
            .collect();
        assert_eq!(covers, [None, fixture.store.photo("Papa/new.jpg").hash]);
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
            folders(&fixture, &root),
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
        assert_eq!(folders(&fixture, &root), found);

        // Once read, a photo that cannot be shown is a problem, not a wait.
        fixture.scan();
        let read = [folder("Famille", 2, 0), folder("Papa", 2, 0)];
        assert_eq!(folders(&fixture, &root), read);

        fixture.library.rename("Papa/c.jpg", "Papa/c.away");
        fixture.inventory().unwrap();
        assert_eq!(folders(&fixture, &root)[1], folder("Papa", 1, 0));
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
        assert_eq!(folders(&fixture, &root), [folder(1, 1)]);

        fixture.scan();
        assert_eq!(folders(&fixture, &root), [folder(2, 0)]);
        let week = Group {
            videos: 1,
            ..group("2019-07-15", 2)
        };
        assert_eq!(weeks(&fixture, &root), [week]);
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
    fn photos_found_by_content_are_given_once_and_latest_first() {
        let (mut fixture, root) = scanned(&[
            ("old.jpg", "2019:07:15 10:00:00"),
            ("recent.jpg", "2020:07:15 10:00:00"),
            ("gone.jpg", "2021:07:15 10:00:00"),
        ]);
        let contents = fixture.store.photo_contents(&root).unwrap();
        let copied = std::fs::read(fixture.library.path().join("old.jpg")).unwrap();
        fixture.library.write("a/copy.jpg", &copied);
        fixture.library.rename("gone.jpg", "gone.txt");
        fixture.scan();

        let photos = fixture.store.photos_by_content(&root, &contents).unwrap();
        let paths: Vec<_> = photos.iter().map(|photo| photo.path.as_str()).collect();
        assert_eq!(paths, ["recent.jpg", "a/copy.jpg"]);
        let sizes = fixture.store.photo_sizes(&root).unwrap();
        assert_eq!(sizes.len(), 2);
        assert_eq!(sizes[&blake3::hash(&copied)], (20, 20));
    }

    #[test]
    fn missing_photos_are_not_shown() {
        let date = "2019:07:14 12:00:00";
        let (mut fixture, root) = scanned(&[("a.jpg", date), ("b.jpg", date)]);
        let (both, _) = fixture.store.file_sizes(&root).unwrap();
        fixture.library.rename("b.jpg", "b.away");
        fixture.scan();
        assert_eq!(fixture.store.file_counts(&root).unwrap().0.ready, 1);
        let (one, videos) = fixture.store.file_sizes(&root).unwrap();
        assert!(0 < one && one < both);
        assert_eq!(videos, 0);
        assert_eq!(weeks(&fixture, &root), [group("2019-07-08", 1)]);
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
