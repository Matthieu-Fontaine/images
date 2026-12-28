//! Photos and videos whose files are strictly identical, whatever their names.

use rusqlite::params;
use serde::Serialize;

use super::{Result, Store};

/// Identical files, and those the answer cannot take into account.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Duplicates {
    /// Those that take the most space first.
    pub groups: Vec<DuplicateGroup>,
    /// Files known but not read yet: they may be copies too.
    pub unread: u32,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct DuplicateGroup {
    /// Content shared by all the copies. Also names the thumbnail of a photo.
    pub hash: String,
    /// Videos have no thumbnail.
    pub is_video: bool,
    pub copies: u32,
    /// Size of one copy, in bytes.
    pub size: u64,
    /// Space regained by keeping a single copy, in bytes.
    pub reclaimable: u64,
}

/// What distinguishes one copy from the others.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct PhotoCopy {
    /// Relative to the library root.
    pub path: String,
    pub size: u64,
    /// Date of the file, not of the photo, which is the same for all the copies.
    /// `YYYY-MM-DDTHH:MM:SS`, local time.
    pub modified_at: String,
}

impl Store {
    pub fn duplicates(&self, root: &str) -> Result<Duplicates> {
        // The hash settles the order of equal sizes, so that groups do not
        // change places from one request to the next.
        let mut statement = self.connection.prepare_cached(
            "SELECT hash, count(*) AS copies, max(size) AS size, min(kind) = 'video' AS is_video
             FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND status = 'done' AND missing = 0
             GROUP BY hash HAVING count(*) > 1
             ORDER BY max(size) * (count(*) - 1) DESC, hash",
        )?;
        let groups = statement.query_map([root], |row| {
            let copies: u32 = row.get("copies")?;
            // SQLite integers are signed; this conversion loses nothing.
            let size = row.get::<_, i64>("size")?.cast_unsigned();
            Ok(DuplicateGroup {
                hash: row.get("hash")?,
                is_video: row.get("is_video")?,
                copies,
                size,
                reclaimable: size * u64::from(copies - 1),
            })
        })?;
        let unread = self.connection.query_row(
            "SELECT count(*) FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND status = 'pending' AND missing = 0",
            [root],
            |row| row.get(0),
        )?;
        Ok(Duplicates {
            groups: groups.collect::<rusqlite::Result<_>>()?,
            unread,
        })
    }

    /// Every present file with this content, in the order of the paths. A
    /// single one means that it has no duplicate, or no longer has.
    pub fn copies(&self, root: &str, hash: &blake3::Hash) -> Result<Vec<PhotoCopy>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT path, size,
                    strftime('%Y-%m-%dT%H:%M:%S',
                             modified_ns / 1000000000, 'unixepoch', 'localtime') AS modified_at
             FROM photo
             WHERE library_id = (SELECT id FROM library WHERE root = ?1)
               AND hash = ?2 AND status = 'done' AND missing = 0
             ORDER BY path",
        )?;
        let rows = statement.query_map(params![root, hash.to_hex().as_str()], |row| {
            Ok(PhotoCopy {
                path: row.get("path")?,
                size: row.get::<_, i64>("size")?.cast_unsigned(),
                modified_at: row.get("modified_at")?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::tests::Fixture;
    use crate::test_support::TestPhoto;

    fn root(fixture: &Fixture) -> String {
        fixture.location().root_name().to_owned()
    }

    fn groups(fixture: &Fixture) -> Vec<DuplicateGroup> {
        fixture.store.duplicates(&root(fixture)).unwrap().groups
    }

    fn paths(fixture: &Fixture, content: &[u8]) -> Vec<String> {
        let copies = fixture
            .store
            .copies(&root(fixture), &blake3::hash(content))
            .unwrap();
        copies.into_iter().map(|copy| copy.path).collect()
    }

    fn group(content: &[u8], copies: u32) -> DuplicateGroup {
        let size = content.len() as u64;
        DuplicateGroup {
            hash: blake3::hash(content).to_hex().to_string(),
            is_video: false,
            copies,
            size,
            reclaimable: size * u64::from(copies - 1),
        }
    }

    #[test]
    fn identical_photos_are_grouped_whatever_their_names() {
        let mut fixture = Fixture::new(&[]);
        let small = TestPhoto::new(40, 30).jpeg();
        let large = TestPhoto::new(400, 300).jpeg();
        fixture.library.write("small.jpg", &small);
        fixture.library.write("Été/copie de small.JPEG", &small);
        fixture.library.write("large.jpg", &large);
        fixture.library.write("Été/large.jpg", &large);
        fixture.library.write("Été/large (2).jpg", &large);
        fixture
            .library
            .write("alone.jpg", &TestPhoto::new(41, 30).jpeg());
        fixture.scan();

        assert_eq!(groups(&fixture), [group(&large, 3), group(&small, 2)]);
        assert_eq!(
            paths(&fixture, &small),
            ["small.jpg", "Été/copie de small.JPEG"]
        );
    }

    #[test]
    fn identical_videos_are_grouped_too() {
        let mut fixture = Fixture::new(&[]);
        let photo = TestPhoto::new(40, 30).jpeg();
        let video = vec![7; photo.len() + 1];
        fixture.library.write("a.jpg", &photo);
        fixture.library.write("b.jpg", &photo);
        fixture.library.write("a.mp4", &video);
        fixture.library.write("Été/copie.MOV", &video);
        fixture.library.write("other.mp4", b"other");
        fixture.scan();

        let videos = DuplicateGroup {
            is_video: true,
            ..group(&video, 2)
        };
        assert_eq!(groups(&fixture), [videos, group(&photo, 2)]);
        assert_eq!(paths(&fixture, &video), ["a.mp4", "Été/copie.MOV"]);
    }

    #[test]
    fn same_picture_in_a_different_file_is_not_a_duplicate() {
        let mut fixture = Fixture::new(&[]);
        let photo = TestPhoto::new(40, 30);
        fixture.library.write("a.jpg", &photo.jpeg());
        let dated = photo.taken("2019:07:14 12:00:00").jpeg();
        fixture.library.write("b.jpg", &dated);
        fixture.scan();
        assert!(groups(&fixture).is_empty());
    }

    #[test]
    fn copies_show_the_date_of_their_own_file() {
        let mut fixture = Fixture::new(&[]);
        let photo = TestPhoto::new(40, 30).taken("2019:07:14 12:00:00").jpeg();
        for (path, seconds) in [("a.jpg", 1_500_000_000), ("b.jpg", 1_600_000_000)] {
            fixture.library.write(path, &photo);
            fixture.library.set_modified(path, seconds);
        }
        fixture.scan();

        let copies = fixture
            .store
            .copies(&root(&fixture), &blake3::hash(&photo))
            .unwrap();
        assert_eq!(copies[0].size, photo.len() as u64);
        // Not the exact time, which depends on the computer's time zone.
        assert!(copies[0].modified_at.starts_with("2017-07-1"));
        assert!(copies[1].modified_at.starts_with("2020-09-13"));
    }

    #[test]
    fn missing_modified_and_undecodable_photos_do_not_count() {
        let mut fixture = Fixture::new(&["broken.jpg", "broken too.jpg"]);
        let photo = TestPhoto::new(40, 30).jpeg();
        for path in ["a.jpg", "b.jpg", "c.jpg"] {
            fixture.library.write(path, &photo);
        }
        fixture.scan();
        assert_eq!(groups(&fixture), [group(&photo, 3)]);

        fixture.library.rename("b.jpg", "b.away");
        fixture.scan();
        assert_eq!(groups(&fixture), [group(&photo, 2)]);

        let edited = TestPhoto::new(41, 30).jpeg();
        fixture.library.write("c.jpg", &edited);
        fixture.scan();
        assert!(groups(&fixture).is_empty());
        assert_eq!(paths(&fixture, &photo), ["a.jpg"]);
    }

    #[test]
    fn photos_not_read_yet_are_counted_apart() {
        let mut fixture = Fixture::new(&[]);
        let photo = TestPhoto::new(40, 30).jpeg();
        fixture.library.write("a.jpg", &photo);
        fixture.library.write("b.jpg", &photo);
        // Without the reading that follows, as after an interruption.
        fixture.inventory().unwrap();
        let expected = Duplicates {
            groups: Vec::new(),
            unread: 2,
        };
        assert_eq!(fixture.store.duplicates(&root(&fixture)).unwrap(), expected);

        fixture.scan();
        let after = fixture.store.duplicates(&root(&fixture)).unwrap();
        assert_eq!((after.groups.len(), after.unread), (1, 0));
    }
}
