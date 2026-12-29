//! What is known about faces, in `<library>/.photo-journal/faces.sqlite`.
//!
//! In the library, unlike the index: the names the user will give cannot be
//! rebuilt, and must follow the photos to another computer.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use photo_core::face::Frame;
use photo_core::face_grouping::FaceToGroup;
use photo_core::inventory::JOURNAL_FOLDER;
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};

use super::Face;

/// Applied in order, once each. A migration used in a real library is never
/// edited: changing the format means adding a file.
const MIGRATIONS: [&str; 3] = [
    include_str!("store/0001_faces.sql"),
    include_str!("store/0002_groups.sql"),
    include_str!("store/0003_names.sql"),
];

/// To be increased when the models or their settings change: descriptions given
/// by two methods cannot be compared, so the photos are then analysed again.
/// Their faces lose their group: the names will then have to be carried over.
const METHOD: i64 = 1;

/// How long to wait while another connection reads or writes.
const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Debug, thiserror::Error)]
pub enum FaceStoreError {
    #[error("impossible d'accéder au dossier des visages ({0})")]
    Folder(io::Error),
    #[error("les visages de cette bibliothèque ont été enregistrés par une version plus récente")]
    TooRecent,
    #[error("les visages contiennent une empreinte de photo non valide : {0}")]
    InvalidHash(String),
    #[error("un autre groupe s'appelle déjà « {0} »")]
    NameTaken(String),
    #[error("ce groupe n'existe plus : il a été réuni à un autre")]
    UnknownGroup,
    #[error("erreur dans le fichier des visages : {0}")]
    Database(#[from] rusqlite::Error),
}

pub(super) type Result<T> = std::result::Result<T, FaceStoreError>;

/// A face, without what is only needed to compare it with others.
#[derive(Debug, PartialEq)]
pub struct GroupedFace {
    pub photo: blake3::Hash,
    pub group: i64,
    pub frame: Frame,
    pub score: f32,
}

pub struct FaceStore {
    connection: Connection,
}

impl FaceStore {
    /// Opens the faces of this library, creating the file if needed.
    pub fn open(root: &Path) -> Result<Self> {
        let path = path(root);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(FaceStoreError::Folder)?;
        }
        let mut connection = Connection::open(path)?;
        prepare(&connection)?;
        connection.pragma_update(None, "journal_mode", "DELETE")?;

        // Two connections opened together must not both create the tables.
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for migration in missing_migrations(&transaction)? {
            transaction.execute_batch(migration)?;
        }
        transaction.pragma_update(None, "user_version", MIGRATIONS.len() as i64)?;
        transaction.commit()?;
        Ok(Self { connection })
    }

    /// To read, or to name a group, even while an analysis writes. `None` for a
    /// library never analysed, which is left untouched.
    pub fn open_existing(root: &Path) -> Result<Option<Self>> {
        let path = path(root);
        if !path.try_exists().map_err(FaceStoreError::Folder)? {
            return Ok(None);
        }
        // Even to read, SQLite may have to repair the file after a crash.
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        prepare(&connection)?;
        match missing_migrations(&connection)?.len() {
            0 => Ok(Some(Self { connection })),
            // An analysis has just created the file, and not its tables yet.
            count if count == MIGRATIONS.len() => Ok(None),
            _ => Self::open(root).map(Some),
        }
    }

    /// Photos that need no new analysis, and the group of each of their faces:
    /// `None` for a face not compared with the others yet.
    pub fn analysed(&self) -> Result<HashMap<blake3::Hash, Vec<Option<i64>>>> {
        let mut statement = self.connection.prepare(
            "SELECT hash, face.id IS NOT NULL, group_number
             FROM photo LEFT JOIN face ON face.photo = photo.hash
             WHERE method = ?1",
        )?;
        let mut rows = statement.query([METHOD])?;
        let mut photos: HashMap<_, Vec<_>> = HashMap::new();
        while let Some(row) = rows.next()? {
            let faces = photos.entry(stored_hash(row.get(0)?)?).or_default();
            if row.get(1)? {
                faces.push(row.get(2)?);
            }
        }
        Ok(photos)
    }

    /// Whether some faces have not been compared with the others yet.
    pub fn has_new_faces(&self) -> Result<bool> {
        Ok(self.connection.query_row(
            "SELECT EXISTS (
                 SELECT 1 FROM face JOIN photo ON photo.hash = face.photo
                 WHERE method = ?1 AND group_number IS NULL)",
            [METHOD],
            |row| row.get(0),
        )?)
    }

    /// Every face, with its identifier. Two kilobytes each.
    ///
    /// Those of photos that are no longer in the library too: the disk may only
    /// be unplugged, and the photo may come back.
    pub fn faces_to_group(&self) -> Result<(Vec<i64>, Vec<FaceToGroup>)> {
        let mut statement = self.connection.prepare(
            "SELECT face.id, hash, group_number, description
             FROM face JOIN photo ON photo.hash = face.photo
             WHERE method = ?1 ORDER BY face.id",
        )?;
        let mut rows = statement.query([METHOD])?;
        let (mut ids, mut faces) = (Vec::new(), Vec::new());
        while let Some(row) = rows.next()? {
            ids.push(row.get(0)?);
            faces.push(FaceToGroup {
                photo: *stored_hash(row.get(1)?)?.as_bytes(),
                group: row.get(2)?,
                description: numbers(row.get_ref(3)?.as_blob().map_err(rusqlite::Error::from)?),
            });
        }
        Ok((ids, faces))
    }

    /// Changes when another connection has written something.
    pub fn version(&self) -> Result<i64> {
        Ok(data_version(&self.connection)?)
    }

    /// Gives faces the number of their group, all at once. Returns `false`, and
    /// does nothing, if another connection has written since `version` was asked
    /// for: the user may have named or joined groups.
    pub fn save_groups(
        &mut self,
        groups: impl Iterator<Item = (i64, i64)>,
        version: i64,
    ) -> Result<bool> {
        // Nobody else can write from here on.
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if data_version(&transaction)? != version {
            return Ok(false);
        }
        {
            let mut update =
                transaction.prepare("UPDATE face SET group_number = ?2 WHERE id = ?1")?;
            for (face, group) in groups {
                update.execute([face, group])?;
            }
        }
        transaction.commit()?;
        Ok(true)
    }

    /// Every face that has a group, group by group, then photo by photo.
    pub fn grouped_faces(&self) -> Result<Vec<GroupedFace>> {
        self.faces_between(i64::MIN, i64::MAX)
    }

    /// Those of this group, photo by photo.
    pub fn faces_of_group(&self, group: i64) -> Result<Vec<GroupedFace>> {
        self.faces_between(group, group)
    }

    /// The first and the last number are included.
    fn faces_between(&self, first: i64, last: i64) -> Result<Vec<GroupedFace>> {
        let mut statement = self.connection.prepare(
            "SELECT hash, group_number, left, top, width, height, score
             FROM face JOIN photo ON photo.hash = face.photo
             WHERE method = ?1 AND group_number BETWEEN ?2 AND ?3
             ORDER BY group_number, face.photo, left",
        )?;
        let mut rows = statement.query([METHOD, first, last])?;
        let mut faces = Vec::new();
        while let Some(row) = rows.next()? {
            faces.push(GroupedFace {
                photo: stored_hash(row.get(0)?)?,
                group: row.get(1)?,
                frame: Frame {
                    left: row.get(2)?,
                    top: row.get(3)?,
                    width: row.get(4)?,
                    height: row.get(5)?,
                },
                score: row.get(6)?,
            });
        }
        Ok(faces)
    }

    /// Names given by the user, by number of group.
    pub fn names(&self) -> Result<HashMap<i64, String>> {
        let mut statement = self
            .connection
            .prepare("SELECT group_number, name FROM group_name")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn named_groups(&self) -> Result<HashSet<i64>> {
        Ok(self.names()?.into_keys().collect())
    }

    /// Gives a group this name, or takes its name away. Two groups never have
    /// the same name, whatever the capital letters.
    pub fn rename(&mut self, group: i64, name: Option<&str>) -> Result<()> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_group(&transaction, group)?;
        if let Some(name) = name {
            let mut others =
                transaction.prepare("SELECT name FROM group_name WHERE group_number <> ?1")?;
            let mut rows = others.query([group])?;
            while let Some(row) = rows.next()? {
                let other: String = row.get(0)?;
                // Not left to SQLite, which ignores the case of A to Z only.
                if other.to_lowercase() == name.to_lowercase() {
                    return Err(FaceStoreError::NameTaken(other));
                }
            }
        }
        transaction.execute("DELETE FROM group_name WHERE group_number = ?1", [group])?;
        if let Some(name) = name {
            transaction.execute(
                "INSERT INTO group_name (group_number, name) VALUES (?1, ?2)",
                params![group, name],
            )?;
        }
        Ok(transaction.commit()?)
    }

    /// The faces of `joined` become faces of `kept`, which keeps its name.
    pub fn join(&mut self, joined: i64, kept: i64) -> Result<()> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_group(&transaction, joined)?;
        check_group(&transaction, kept)?;
        if joined == kept {
            return Ok(());
        }
        transaction.execute(
            "UPDATE face SET group_number = ?2 WHERE group_number = ?1",
            [joined, kept],
        )?;
        transaction.execute("DELETE FROM group_name WHERE group_number = ?1", [joined])?;
        Ok(transaction.commit()?)
    }

    /// Keeps the faces of a photo, in place of what an older method found.
    pub fn save(&mut self, photo: &blake3::Hash, faces: &[Face]) -> Result<()> {
        let hash = photo.to_hex();
        let hash = hash.as_str();
        // All or nothing: a photo known as analysed has all its faces.
        let transaction = self.connection.transaction()?;
        transaction.execute("DELETE FROM face WHERE photo = ?1", [hash])?;
        transaction.execute(
            "INSERT INTO photo (hash, method) VALUES (?1, ?2)
             ON CONFLICT (hash) DO UPDATE SET method = excluded.method",
            params![hash, METHOD],
        )?;
        {
            let mut insert = transaction.prepare_cached(
                "INSERT INTO face (photo, left, top, width, height, score, description)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for face in faces {
                let description: Vec<u8> = face
                    .description
                    .iter()
                    .flat_map(|value| value.to_le_bytes())
                    .collect();
                insert.execute(params![
                    hash,
                    face.frame.left,
                    face.frame.top,
                    face.frame.width,
                    face.frame.height,
                    face.score,
                    description
                ])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }
}

fn prepare(connection: &Connection) -> rusqlite::Result<()> {
    connection.busy_timeout(PATIENCE)?;
    // Each commit reaches the disk. Slower, but negligible next to the analysis
    // of a photo.
    connection.pragma_update(None, "synchronous", "FULL")?;
    connection.pragma_update(None, "foreign_keys", true)
}

fn data_version(connection: &Connection) -> rusqlite::Result<i64> {
    connection.pragma_query_value(None, "data_version", |row| row.get(0))
}

/// The page may show a group that has since been joined to another.
fn check_group(connection: &Connection, group: i64) -> Result<()> {
    let exists: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM face WHERE group_number = ?1)
             OR EXISTS (SELECT 1 FROM group_name WHERE group_number = ?1)",
        [group],
        |row| row.get(0),
    )?;
    exists.then_some(()).ok_or(FaceStoreError::UnknownGroup)
}

fn stored_hash(hash: String) -> Result<blake3::Hash> {
    blake3::Hash::from_hex(&hash).map_err(|_| FaceStoreError::InvalidHash(hash))
}

/// The opposite of what [`FaceStore::save`] writes.
fn numbers(blob: &[u8]) -> Vec<f32> {
    let (values, _) = blob.as_chunks::<4>();
    values.iter().copied().map(f32::from_le_bytes).collect()
}

fn missing_migrations(connection: &Connection) -> Result<&'static [&'static str]> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    usize::try_from(version)
        .ok()
        .and_then(|version| MIGRATIONS.get(version..))
        .ok_or(FaceStoreError::TooRecent)
}

fn path(root: &Path) -> PathBuf {
    root.join(JOURNAL_FOLDER).join("faces.sqlite")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::tests::face;
    use crate::test_support::TestFolder;

    #[test]
    fn faces_are_kept_from_one_opening_to_the_next() {
        let library = TestFolder::new();
        assert!(FaceStore::open_existing(library.path()).unwrap().is_none());
        assert!(library.snapshot().is_empty());

        let (group, landscape) = (blake3::hash(b"group"), blake3::hash(b"landscape"));
        let mut store = FaceStore::open(library.path()).unwrap();
        store.save(&group, &[face(0.1), face(0.6)]).unwrap();
        store.save(&landscape, &[]).unwrap();
        drop(store);

        let store = FaceStore::open_existing(library.path()).unwrap().unwrap();
        let expected = HashMap::from([(group, vec![None, None]), (landscape, vec![])]);
        assert_eq!(store.analysed().unwrap(), expected);
        let left: f32 = store
            .connection
            .query_row("SELECT left FROM face ORDER BY id", [], |row| row.get(0))
            .unwrap();
        assert_eq!(left, 0.1);
        let (_, faces) = store.faces_to_group().unwrap();
        assert_eq!(faces[0].description, [0.6, 0.8]);
        assert_eq!(faces[0].photo, *group.as_bytes());
    }

    #[test]
    fn groups_are_kept_until_the_photo_is_analysed_again() {
        let library = TestFolder::new();
        let photo = blake3::hash(b"photo");
        let mut store = FaceStore::open(library.path()).unwrap();
        assert!(!store.has_new_faces().unwrap());
        store.save(&photo, &[face(0.1), face(0.6)]).unwrap();
        assert!(store.has_new_faces().unwrap());

        let (ids, _) = store.faces_to_group().unwrap();
        let version = store.version().unwrap();
        assert!(
            store
                .save_groups(ids.into_iter().zip([5, 8]), version)
                .unwrap()
        );
        assert!(!store.has_new_faces().unwrap());
        let mut groups = store.analysed().unwrap().remove(&photo).unwrap();
        groups.sort();
        assert_eq!(groups, [Some(5), Some(8)]);

        store.save(&photo, &[face(0.1)]).unwrap();
        assert!(store.has_new_faces().unwrap());
    }

    /// Two photos of one face each, in groups 1 and 2.
    fn two_groups(library: &TestFolder) -> FaceStore {
        let mut store = FaceStore::open(library.path()).unwrap();
        for photo in [b"a", b"b"] {
            store.save(&blake3::hash(photo), &[face(0.1)]).unwrap();
        }
        let (ids, _) = store.faces_to_group().unwrap();
        let version = store.version().unwrap();
        store
            .save_groups(ids.into_iter().zip([1, 2]), version)
            .unwrap();
        store
    }

    #[test]
    fn a_group_is_named_and_two_never_have_the_same_name() {
        let library = TestFolder::new();
        let mut store = two_groups(&library);
        store.rename(1, Some("Élise")).unwrap();
        let taken = store.rename(2, Some("élise"));
        assert!(matches!(taken, Err(FaceStoreError::NameTaken(name)) if name == "Élise"));
        // Its own name, with other capital letters.
        store.rename(1, Some("ÉLISE")).unwrap();
        assert!(matches!(
            store.rename(3, Some("Paul")),
            Err(FaceStoreError::UnknownGroup)
        ));
        drop(store);

        let mut store = FaceStore::open_existing(library.path()).unwrap().unwrap();
        assert_eq!(
            store.names().unwrap(),
            HashMap::from([(1, "ÉLISE".to_owned())])
        );
        store.rename(1, None).unwrap();
        assert!(store.names().unwrap().is_empty());
        store.rename(2, Some("Élise")).unwrap();
    }

    #[test]
    fn joined_groups_keep_one_name_and_every_face() {
        let library = TestFolder::new();
        let mut store = two_groups(&library);
        store.rename(1, Some("Loulou")).unwrap();
        store.rename(2, Some("Louis")).unwrap();
        store.join(2, 2).unwrap();
        store.join(1, 2).unwrap();
        assert_eq!(
            store.names().unwrap(),
            HashMap::from([(2, "Louis".to_owned())])
        );
        assert_eq!(store.faces_of_group(2).unwrap().len(), 2);
        assert_eq!(store.grouped_faces().unwrap().len(), 2);
        assert!(matches!(
            store.join(1, 2),
            Err(FaceStoreError::UnknownGroup)
        ));
    }

    #[test]
    fn groups_computed_before_a_change_by_the_user_are_not_saved() {
        let library = TestFolder::new();
        let mut store = two_groups(&library);
        let version = store.version().unwrap();
        let mut page = FaceStore::open_existing(library.path()).unwrap().unwrap();
        page.join(2, 1).unwrap();
        assert!(!store.save_groups([(1, 2)].into_iter(), version).unwrap());
        assert_eq!(store.faces_of_group(1).unwrap().len(), 2);
        let version = store.version().unwrap();
        assert!(store.save_groups([(1, 2)].into_iter(), version).unwrap());
    }

    #[test]
    fn faces_saved_before_the_groups_are_kept() {
        let library = TestFolder::new();
        library.write(".photo-journal/faces.sqlite", b"");
        let old = Connection::open(path(library.path())).unwrap();
        old.execute_batch(MIGRATIONS[0]).unwrap();
        old.execute_batch(
            "INSERT INTO photo VALUES (printf('%064d', 1), 1);
             INSERT INTO face VALUES (1, printf('%064d', 1), 0, 0, 1, 1, 0.9, x'0000803f');
             PRAGMA user_version = 1;",
        )
        .unwrap();
        drop(old);

        let store = FaceStore::open_existing(library.path()).unwrap().unwrap();
        assert!(store.has_new_faces().unwrap());
        assert_eq!(store.faces_to_group().unwrap().1[0].description, [1.0]);
    }

    #[test]
    fn another_method_means_analysing_again_without_adding_faces() {
        let library = TestFolder::new();
        let photo = blake3::hash(b"photo");
        let mut store = FaceStore::open(library.path()).unwrap();
        store.save(&photo, &[face(0.1), face(0.6)]).unwrap();
        store
            .connection
            .execute("UPDATE photo SET method = 0", [])
            .unwrap();
        assert!(store.analysed().unwrap().is_empty());

        store.save(&photo, &[face(0.2)]).unwrap();
        assert_eq!(
            store.analysed().unwrap(),
            HashMap::from([(photo, vec![None])])
        );
    }

    #[test]
    fn the_faces_can_be_read_while_an_analysis_writes() {
        let library = TestFolder::new();
        // Created, but still empty: an analysis is starting.
        library.write(".photo-journal/faces.sqlite", b"");
        assert!(FaceStore::open_existing(library.path()).unwrap().is_none());

        let mut writer = FaceStore::open(library.path()).unwrap();
        writer.save(&blake3::hash(b"a"), &[]).unwrap();
        let transaction = writer
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        transaction.execute("DELETE FROM photo", []).unwrap();
        let reader = FaceStore::open_existing(library.path()).unwrap().unwrap();
        assert_eq!(reader.analysed().unwrap().len(), 1);
    }

    #[test]
    fn a_file_from_a_newer_version_is_refused() {
        let library = TestFolder::new();
        let store = FaceStore::open(library.path()).unwrap();
        store
            .connection
            .pragma_update(None, "user_version", 99)
            .unwrap();
        drop(store);
        let refused = FaceStore::open(library.path()).err().unwrap();
        assert!(matches!(refused, FaceStoreError::TooRecent));
    }
}
