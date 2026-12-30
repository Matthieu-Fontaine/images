//! What the user says of the groups. Each action is recorded with what it
//! replaces, and can be undone: the latest first, so that everything is then as
//! it was before. Once undone, it stays in the history.

use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use serde::Serialize;

use super::{FaceStore, FaceStoreError, Result};
use crate::history::PAGE;

const COLUMNS: &str = "id, kind, name_before, name_after, faces, made_at, undone_at";

/// An action of the user, in terms the page can turn into a sentence.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Correction {
    pub id: i64,
    /// `name`, `join`, `remove` or `give`.
    pub action: String,
    /// Names of the group before and after. `None` if it had none.
    pub before: Option<String>,
    pub after: Option<String>,
    /// How many have changed group.
    pub faces: i64,
    /// UTC, `YYYY-MM-DDTHH:MM:SSZ`. `None` if it was made before the dates were
    /// kept.
    pub made_at: Option<String>,
    /// `None` as long as it stands.
    pub undone_at: Option<String>,
}

impl FaceStore {
    /// The one that can be undone.
    pub fn latest_correction(&self) -> Result<Option<Correction>> {
        Ok(self
            .connection
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM correction WHERE undone_at IS NULL
                     ORDER BY id DESC LIMIT 1"
                ),
                [],
                correction,
            )
            .optional()?)
    }

    /// One page of the history, latest first, with those that were undone;
    /// `before` gives the following page.
    pub fn corrections(&self, before: Option<i64>) -> Result<Vec<Correction>> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {COLUMNS} FROM correction WHERE ?1 IS NULL OR id < ?1
             ORDER BY id DESC LIMIT ?2"
        ))?;
        let rows = statement.query_map(params![before, PAGE], correction)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Gives a group this name, or takes its name away. Two groups never have
    /// the same name, whatever the capital letters.
    pub fn rename(&mut self, group: i64, name: Option<&str>) -> Result<()> {
        let change = self.change()?;
        check_group(&change, group)?;
        let before = name_of(&change, group)?;
        if before.as_deref() == name {
            return Ok(());
        }
        if let Some(name) = name
            && let Some((other, taken)) = group_named(&change, name)?
            && other != group
        {
            return Err(FaceStoreError::NameTaken(taken));
        }
        let id = record(&change, "name", before.as_deref(), name)?;
        set_name(&change, id, group, name)?;
        Ok(change.commit()?)
    }

    /// The faces of `joined` become faces of `kept`, which keeps its name.
    pub fn join(&mut self, joined: i64, kept: i64) -> Result<()> {
        let change = self.change()?;
        check_group(&change, joined)?;
        check_group(&change, kept)?;
        if joined == kept {
            return Ok(());
        }
        let (before, after) = (name_of(&change, joined)?, name_of(&change, kept)?);
        let id = record(&change, "join", before.as_deref(), after.as_deref())?;
        let faces = ids(
            &change,
            "SELECT id FROM face WHERE group_number = ?1",
            joined,
        )?;
        move_faces(&change, id, &faces, |_| kept)?;
        set_name(&change, id, joined, None)?;
        // Who was not one of them is not one of the whole either.
        change.execute(
            "INSERT OR IGNORE INTO refusal (face, group_number, correction)
             SELECT face, ?2, ?3 FROM refusal WHERE group_number = ?1",
            [joined, kept, id],
        )?;
        Ok(change.commit()?)
    }

    /// Takes out of a group its faces of these photos: it is not the same person.
    /// They go to the group of this name, made if needed. Without a name, each is
    /// then alone. No computation will bring them back.
    pub fn take_out(
        &mut self,
        group: i64,
        photos: &[blake3::Hash],
        name: Option<&str>,
    ) -> Result<()> {
        let change = self.change()?;
        check_group(&change, group)?;
        let mut faces: Vec<i64> = Vec::new();
        {
            let mut statement =
                change.prepare("SELECT id FROM face WHERE photo = ?1 AND group_number = ?2")?;
            for photo in photos {
                let rows = statement.query_map(params![photo.to_hex().as_str(), group], |row| {
                    row.get::<_, i64>(0)
                })?;
                faces.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
            }
        }
        if faces.is_empty() {
            return Err(FaceStoreError::NoLongerInGroup);
        }
        let before = name_of(&change, group)?;
        let next = last_number(&change)? + 1;
        let known = name.map(|name| group_named(&change, name)).transpose()?;
        let known = known.flatten();
        if known.as_ref().is_some_and(|(number, _)| *number == group) {
            return Ok(());
        }

        // The spelling of the group that exists wins.
        let after = known.as_ref().map(|(_, name)| name.as_str()).or(name);
        let kind = if name.is_some() { "give" } else { "remove" };
        let id = record(&change, kind, before.as_deref(), after)?;
        match (&known, name) {
            (Some((number, _)), _) => move_faces(&change, id, &faces, |_| *number)?,
            (None, Some(name)) => {
                move_faces(&change, id, &faces, |_| next)?;
                set_name(&change, id, next, Some(name))?;
            }
            (None, None) => move_faces(&change, id, &faces, |index| next + index)?,
        }
        {
            let mut refuse = change.prepare(
                "INSERT OR IGNORE INTO refusal (face, group_number, correction)
                 VALUES (?1, ?2, ?3)",
            )?;
            for face in &faces {
                refuse.execute([*face, group, id])?;
            }
        }
        // Otherwise a name without anyone would still be taken.
        if ids(
            &change,
            "SELECT id FROM face WHERE group_number = ?1 LIMIT 1",
            group,
        )?
        .is_empty()
        {
            set_name(&change, id, group, None)?;
        }
        Ok(change.commit()?)
    }

    /// Puts everything back as it was before this correction, which must be the
    /// latest. Faces that have joined a group since then stay in it.
    pub fn undo(&mut self, id: i64) -> Result<()> {
        let change = self.change()?;
        let latest: Option<i64> = change.query_row(
            "SELECT max(id) FROM correction WHERE undone_at IS NULL",
            [],
            |row| row.get(0),
        )?;
        if latest != Some(id) {
            return Err(FaceStoreError::NotTheLatest);
        }
        change.execute(
            "UPDATE face SET group_number = corrected_face.group_number FROM corrected_face
             WHERE corrected_face.face = face.id AND correction = ?1",
            [id],
        )?;
        change.execute(
            "DELETE FROM group_name WHERE group_number IN
                 (SELECT group_number FROM corrected_name WHERE correction = ?1)",
            [id],
        )?;
        change.execute(
            "INSERT INTO group_name (group_number, name)
             SELECT group_number, name FROM corrected_name
             WHERE correction = ?1 AND name IS NOT NULL",
            [id],
        )?;
        // Its details have served: kept, they would still hold faces apart.
        for table in ["corrected_face", "corrected_name", "refusal"] {
            change.execute(&format!("DELETE FROM {table} WHERE correction = ?1"), [id])?;
        }
        change.execute(
            "UPDATE correction SET undone_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?1",
            [id],
        )?;
        Ok(change.commit()?)
    }

    /// Nobody else can write until it is committed. Dropped, it changes nothing.
    fn change(&mut self) -> Result<Transaction<'_>> {
        Ok(self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?)
    }
}

fn correction(row: &Row) -> rusqlite::Result<Correction> {
    Ok(Correction {
        id: row.get("id")?,
        action: row.get("kind")?,
        before: row.get("name_before")?,
        after: row.get("name_after")?,
        faces: row.get("faces")?,
        made_at: row.get("made_at")?,
        undone_at: row.get("undone_at")?,
    })
}

/// The largest number ever given to a group that still means something. One that
/// is only in the corrections comes back when they are undone.
pub(super) fn last_number(connection: &Connection) -> rusqlite::Result<i64> {
    connection.query_row(
        "SELECT max(
             (SELECT coalesce(max(group_number), 0) FROM face),
             (SELECT coalesce(max(group_number), 0) FROM group_name),
             (SELECT coalesce(max(group_number), 0) FROM corrected_face),
             (SELECT coalesce(max(group_number), 0) FROM corrected_name),
             (SELECT coalesce(max(group_number), 0) FROM refusal))",
        [],
        |row| row.get(0),
    )
}

/// A computation has put the first group in the second: what the user had said of
/// one, and could still undo, is now about the other.
pub(super) fn follow_union(change: &Transaction, joined: i64, kept: i64) -> rusqlite::Result<()> {
    for sql in [
        "INSERT OR IGNORE INTO refusal (face, group_number, correction)
         SELECT face, ?2, correction FROM refusal WHERE group_number = ?1",
        "UPDATE corrected_face SET group_number = ?2 WHERE group_number = ?1",
        "UPDATE OR REPLACE corrected_name SET group_number = ?2 WHERE group_number = ?1",
    ] {
        change.execute(sql, [joined, kept])?;
    }
    Ok(())
}

fn record(
    change: &Transaction,
    kind: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> Result<i64> {
    change.execute(
        "INSERT INTO correction (kind, name_before, name_after, faces, made_at)
         VALUES (?1, ?2, ?3, 0, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))",
        params![kind, before, after],
    )?;
    Ok(change.last_insert_rowid())
}

/// `to` gives the new group of each face, from its place in the list.
fn move_faces(
    change: &Transaction,
    correction: i64,
    faces: &[i64],
    to: impl Fn(i64) -> i64,
) -> Result<()> {
    let mut remember = change.prepare(
        "INSERT INTO corrected_face (correction, face, group_number)
         SELECT ?1, id, group_number FROM face WHERE id = ?2",
    )?;
    let mut update = change.prepare("UPDATE face SET group_number = ?2 WHERE id = ?1")?;
    for (index, face) in (0..).zip(faces) {
        remember.execute([correction, *face])?;
        update.execute([*face, to(index)])?;
    }
    change.execute(
        "UPDATE correction SET faces =
             (SELECT count(*) FROM corrected_face WHERE correction = ?1)
         WHERE id = ?1",
        [correction],
    )?;
    Ok(())
}

fn set_name(change: &Transaction, correction: i64, group: i64, name: Option<&str>) -> Result<()> {
    change.execute(
        "INSERT INTO corrected_name (correction, group_number, name) VALUES (?1, ?2, ?3)",
        params![correction, group, name_of(change, group)?],
    )?;
    change.execute("DELETE FROM group_name WHERE group_number = ?1", [group])?;
    if let Some(name) = name {
        change.execute(
            "INSERT INTO group_name (group_number, name) VALUES (?1, ?2)",
            params![group, name],
        )?;
    }
    Ok(())
}

fn name_of(connection: &Connection, group: i64) -> Result<Option<String>> {
    Ok(connection
        .query_row(
            "SELECT name FROM group_name WHERE group_number = ?1",
            [group],
            |row| row.get(0),
        )
        .optional()?)
}

/// The group that has this name, and how it is written.
fn group_named(connection: &Connection, name: &str) -> Result<Option<(i64, String)>> {
    let mut statement = connection.prepare("SELECT group_number, name FROM group_name")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let other: String = row.get(1)?;
        // Not left to SQLite, which ignores the case of A to Z only.
        if other.to_lowercase() == name.to_lowercase() {
            return Ok(Some((row.get(0)?, other)));
        }
    }
    Ok(None)
}

fn ids(connection: &Connection, sql: &str, group: i64) -> Result<Vec<i64>> {
    let mut statement = connection.prepare(sql)?;
    let rows = statement.query_map([group], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::atomic::AtomicBool;

    use super::super::MIGRATIONS;
    use super::*;
    use crate::faces::analysis::group;
    use crate::faces::tests::face;
    use crate::test_support::TestFolder;

    fn hash(photo: &str) -> blake3::Hash {
        blake3::hash(photo.as_bytes())
    }

    /// One face on each photo, in these groups.
    fn store(photos: &[(&str, i64)]) -> (TestFolder, FaceStore) {
        let folder = TestFolder::new();
        let mut store = FaceStore::open(folder.path()).unwrap();
        for (photo, _) in photos {
            store.save(&hash(photo), &[face(0.1)]).unwrap();
        }
        let version = store.version().unwrap();
        let (ids, _) = store.faces_to_group().unwrap();
        let groups = ids.into_iter().zip(photos.iter().map(|(_, group)| *group));
        assert!(store.save_groups(groups, &[], version).unwrap());
        (folder, store)
    }

    /// Photos and name of each group.
    fn state(store: &FaceStore) -> BTreeMap<i64, (Option<String>, usize)> {
        let mut state = BTreeMap::new();
        for (number, name) in store.names().unwrap() {
            state.insert(number, (Some(name), 0));
        }
        for face in store.grouped_faces().unwrap() {
            state.entry(face.group).or_insert((None, 0)).1 += 1;
        }
        state
    }

    fn undo_latest(store: &mut FaceStore) {
        let id = store.latest_correction().unwrap().unwrap().id;
        store.undo(id).unwrap();
    }

    fn compute(store: &mut FaceStore) {
        assert!(group(store, &AtomicBool::new(false)).unwrap());
    }

    fn group_of(store: &FaceStore, photo: &str) -> i64 {
        store.analysed().unwrap()[&hash(photo)][0].unwrap()
    }

    #[test]
    fn every_correction_can_be_undone_one_after_the_other() {
        let (folder, mut store) =
            store(&[("a", 1), ("b", 1), ("c", 1), ("d", 2), ("e", 2), ("f", 3)]);
        let mut states = vec![state(&store)];
        store.rename(1, Some("Camille")).unwrap();
        states.push(state(&store));
        store.rename(2, Some("Louis")).unwrap();
        states.push(state(&store));
        store.take_out(1, &[hash("a")], None).unwrap();
        states.push(state(&store));
        store.take_out(1, &[hash("b")], Some("louis")).unwrap();
        states.push(state(&store));
        store.take_out(2, &[hash("d")], Some("Nour")).unwrap();
        states.push(state(&store));
        store.join(2, 1).unwrap();
        states.push(state(&store));
        store.rename(1, None).unwrap();

        // Kept with the application closed.
        drop(store);
        let mut store = FaceStore::open(folder.path()).unwrap();
        while let Some(expected) = states.pop() {
            undo_latest(&mut store);
            assert_eq!(state(&store), expected);
        }
        assert_eq!(store.latest_correction().unwrap(), None);
    }

    #[test]
    fn a_correction_says_what_it_did() {
        let (_folder, mut store) = store(&[("a", 1), ("b", 1), ("c", 2)]);
        let latest = |store: &FaceStore| {
            let latest = store.latest_correction().unwrap().unwrap();
            (latest.action, latest.before, latest.after, latest.faces)
        };
        let text = |text: &str| Some(text.to_owned());
        store.rename(1, Some("Léa")).unwrap();
        assert_eq!(latest(&store), ("name".into(), None, text("Léa"), 0));
        store.take_out(1, &[hash("a")], None).unwrap();
        assert_eq!(latest(&store), ("remove".into(), text("Léa"), None, 1));
        store.rename(2, Some("Paul")).unwrap();
        store.take_out(1, &[hash("b")], Some("PAUL")).unwrap();
        assert_eq!(
            latest(&store),
            ("give".into(), text("Léa"), text("Paul"), 1)
        );
        // Nobody is left: the name is free again.
        assert_eq!(state(&store).len(), 2);
        store.rename(2, Some("Léa")).unwrap();
        // The same name again is not a correction.
        let before = store.latest_correction().unwrap();
        store.rename(2, Some("Léa")).unwrap();
        assert_eq!(store.latest_correction().unwrap(), before);
    }

    #[test]
    fn what_was_undone_stays_in_the_history() {
        let (_folder, mut store) = store(&[("a", 1), ("b", 1), ("c", 2)]);
        store.rename(1, Some("Léa")).unwrap();
        store.take_out(1, &[hash("a")], None).unwrap();
        undo_latest(&mut store);
        store.join(2, 1).unwrap();

        let all = store.corrections(None).unwrap();
        let said: Vec<_> = all
            .iter()
            .map(|one| (one.action.as_str(), one.undone_at.is_some()))
            .collect();
        assert_eq!(said, [("join", false), ("remove", true), ("name", false)]);
        assert!(all.iter().all(|one| one.made_at.is_some()));
        assert_eq!(store.corrections(Some(all[0].id)).unwrap(), all[1..]);

        // The one already undone is passed over.
        undo_latest(&mut store);
        undo_latest(&mut store);
        assert_eq!(store.latest_correction().unwrap(), None);
        assert!(store.names().unwrap().is_empty());
        assert_eq!(store.corrections(None).unwrap().len(), 3);
    }

    #[test]
    fn a_correction_older_than_the_dates_is_kept_and_can_be_undone() {
        let folder = TestFolder::new();
        let old = Connection::open(folder.path().join("faces.sqlite")).unwrap();
        for migration in &MIGRATIONS[..4] {
            old.execute_batch(migration).unwrap();
        }
        old.execute_batch(
            "INSERT INTO group_name VALUES (1, 'Léa');
             INSERT INTO correction (kind, name_after, faces) VALUES ('name', 'Léa', 0);
             INSERT INTO corrected_name VALUES (1, 1, NULL);
             PRAGMA user_version = 4;",
        )
        .unwrap();
        drop(old);

        let mut store = FaceStore::open_existing(folder.path()).unwrap().unwrap();
        let known = store.corrections(None).unwrap();
        assert_eq!((known.len(), &known[0].made_at), (1, &None));
        undo_latest(&mut store);
        assert!(store.names().unwrap().is_empty());
        assert!(store.corrections(None).unwrap()[0].undone_at.is_some());
    }

    #[test]
    fn what_is_out_of_date_is_refused() {
        let (_folder, mut store) = store(&[("a", 1), ("b", 1), ("c", 2)]);
        store.rename(1, Some("Léa")).unwrap();
        let first = store.latest_correction().unwrap().unwrap().id;
        store.rename(2, Some("Paul")).unwrap();
        assert!(matches!(
            store.undo(first),
            Err(FaceStoreError::NotTheLatest)
        ));
        let gone = store.take_out(1, &[hash("c")], None);
        assert!(matches!(gone, Err(FaceStoreError::NoLongerInGroup)));
        assert!(matches!(
            store.take_out(9, &[hash("a")], None),
            Err(FaceStoreError::UnknownGroup)
        ));
        // Undone twice, by two clicks.
        undo_latest(&mut store);
        undo_latest(&mut store);
        assert!(matches!(
            store.undo(first),
            Err(FaceStoreError::NotTheLatest)
        ));
    }

    #[test]
    fn a_face_taken_out_never_comes_back_by_itself() {
        // Every face is alike: a computation wants them all together.
        let (_folder, mut store) = store(&[("a", 1), ("b", 1), ("c", 1)]);
        store.take_out(1, &[hash("a")], None).unwrap();
        let alone = group_of(&store, "a");
        for new in ["d", "e"] {
            store.save(&hash(new), &[face(0.1)]).unwrap();
            compute(&mut store);
            assert_ne!(group_of(&store, "a"), group_of(&store, "b"));
        }
        // The new ones went to one or the other.
        assert_eq!(state(&store).len(), 2);

        undo_latest(&mut store);
        assert_eq!(group_of(&store, "a"), 1);
        assert_ne!(alone, 1);
        // Forgotten with the correction: they may be joined again.
        store.save(&hash("f"), &[face(0.1)]).unwrap();
        compute(&mut store);
        assert_eq!(state(&store).len(), 1);
    }

    #[test]
    fn a_refusal_follows_the_group_when_it_is_joined_to_another() {
        let (_folder, mut store) = store(&[("a", 1), ("b", 1), ("c", 2)]);
        store.take_out(1, &[hash("a")], None).unwrap();
        store.join(1, 2).unwrap();
        store.save(&hash("d"), &[face(0.1)]).unwrap();
        compute(&mut store);
        assert_ne!(group_of(&store, "a"), group_of(&store, "b"));
    }

    #[test]
    fn an_undo_finds_its_group_after_a_computation_has_joined_it() {
        let (_folder, mut store) = store(&[("a", 5), ("b", 5), ("old", 2)]);
        store.take_out(5, &[hash("a")], Some("Léa")).unwrap();
        // A new face shows that groups 2 and 5 are one, and 2 is older.
        store.save(&hash("new"), &[face(0.1)]).unwrap();
        let named = group_of(&store, "a");
        compute(&mut store);
        let whole = group_of(&store, "b");
        undo_latest(&mut store);
        assert_eq!(group_of(&store, "a"), whole);
        assert_ne!(whole, named);
        assert!(store.names().unwrap().is_empty());
    }

    #[test]
    fn a_number_that_an_undo_would_bring_back_is_not_given_again() {
        let (_folder, mut store) = store(&[("a", 1), ("b", 2)]);
        store.join(2, 1).unwrap();
        store.save(&hash("two"), &[face(0.1), face(0.5)]).unwrap();
        compute(&mut store);
        assert_eq!(state(&store).keys().copied().collect::<Vec<_>>(), [1, 3]);
    }
}
