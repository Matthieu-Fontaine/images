//! These tests try to lose or overwrite a photo, in temporary folders only.

use std::path::PathBuf;
use std::time::SystemTime;

use photo_core::inventory::JOURNAL_FOLDER;

use super::*;
use crate::history::{self, Event};
use crate::scan::tests::Fixture;
use crate::test_support::{TestFolder, TestPhoto};

type Files = Vec<(PathBuf, Vec<u8>, SystemTime)>;

struct Library {
    folder: TestFolder,
    root: PathBuf,
}

impl Library {
    /// Each file contains its own path, so that a mix-up would be noticed.
    fn new(files: &[&str]) -> Self {
        let folder = TestFolder::new();
        for (index, file) in files.iter().enumerate() {
            folder.write(file, file.as_bytes());
            folder.set_modified(file, 1_000_000_000 + index as u64);
        }
        // As the application does; on Windows it also allows very long paths.
        let root = folder.path().canonicalize().unwrap();
        Self { folder, root }
    }

    /// The move of a photo as it is now on the disk.
    fn relocation(&self, source: &str, destination: &str) -> Relocation {
        let metadata = self.root.join(source).metadata().unwrap();
        Relocation {
            source: path(source),
            destination: path(destination),
            stamp: FileStamp::new(metadata.len(), metadata.modified().unwrap()),
        }
    }

    fn move_one(&self, source: &str, destination: &str) -> Result<(), MoveError> {
        self.move_as(self.relocation(source, destination))
    }

    fn move_as(&self, relocation: Relocation) -> Result<(), MoveError> {
        let mut results = move_photos(&self.root, &[relocation]).unwrap().results;
        assert_eq!(results.len(), 1);
        results.remove(0)
    }

    /// Every file but the journal.
    fn files(&self) -> Files {
        let mut files = self.folder.snapshot();
        files.retain(|(path, ..)| !path.to_str().unwrap().contains(JOURNAL_FOLDER));
        files
    }

    fn content(&self, relative: &str) -> Vec<u8> {
        std::fs::read(self.root.join(relative)).unwrap()
    }

    fn has(&self, relative: &str) -> bool {
        self.root.join(relative).exists()
    }

    fn states(&self) -> Vec<String> {
        Journal::open(&self.root).unwrap().states()
    }
}

fn path(text: &str) -> RelativePath {
    RelativePath::new(Path::new(text)).unwrap()
}

#[test]
fn a_move_and_its_reverse_change_nothing_else() {
    let library = Library::new(&["Été/a.jpg", "Été/a.xmp", "b.jpg", "cv.pdf"]);
    let before = library.files();

    library.move_one("Été/a.jpg", "Noël/2020/a.jpg").unwrap();
    assert!(!library.has("Été/a.jpg"));
    assert_eq!(library.content("Noël/2020/a.jpg"), "Été/a.jpg".as_bytes());
    assert_eq!(library.files().len(), before.len());

    library.move_one("Noël/2020/a.jpg", "Été/a.jpg").unwrap();
    // Paths, contents and dates.
    assert_eq!(library.files(), before);
    assert_eq!(library.states(), ["moved", "moved"]);
}

#[test]
fn an_existing_file_is_never_replaced() {
    let library = Library::new(&["a.jpg", "Été/a.jpg", "other/A.JPG"]);
    // Even an exact copy, with the same date.
    library.folder.copy("a.jpg", "copy/a.jpg");
    library.folder.set_modified("copy/a.jpg", 1_000_000_000);
    let before = library.files();

    for destination in ["Été/a.jpg", "copy/a.jpg"] {
        let result = library.move_one("a.jpg", destination);
        assert!(matches!(result, Err(MoveError::NameTaken)), "{result:?}");
    }
    // For Windows, these two names are the same.
    if cfg!(windows) {
        let result = library.move_one("a.jpg", "other/a.jpg");
        assert!(matches!(result, Err(MoveError::NameTaken)), "{result:?}");
    }
    assert_eq!(library.files(), before);
}

#[test]
fn a_folder_with_the_wanted_name_is_not_replaced_either() {
    let library = Library::new(&["a.jpg", "x/a.jpg/inside.jpg"]);
    let before = library.files();
    let result = library.move_one("a.jpg", "x/a.jpg");
    assert!(matches!(result, Err(MoveError::NameTaken)), "{result:?}");
    assert_eq!(library.files(), before);
}

#[test]
fn a_refusal_does_not_stop_the_other_photos() {
    let library = Library::new(&["a.jpg", "b.jpg", "c.jpg", "x/b.jpg"]);
    let relocations = [
        library.relocation("a.jpg", "x/a.jpg"),
        library.relocation("b.jpg", "x/b.jpg"),
        library.relocation("c.jpg", "x/c.jpg"),
        // Two photos cannot take the same place in one operation either.
        library.relocation("b.jpg", "x/c.jpg"),
    ];
    let results = move_photos(&library.root, &relocations).unwrap().results;
    let moved: Vec<_> = results.iter().map(Result::is_ok).collect();
    assert_eq!(moved, [true, false, true, false]);
    assert_eq!(library.states(), ["moved", "refused", "moved", "refused"]);
    assert_eq!(library.content("b.jpg"), b"b.jpg");
    assert_eq!(library.content("x/b.jpg"), b"x/b.jpg");
    assert_eq!(library.content("x/c.jpg"), b"c.jpg");
}

#[test]
fn only_the_photo_the_user_saw_can_move() {
    let library = Library::new(&["a.jpg", "notes.pdf", "film.mp4"]);
    let video_as_photo = library.move_one("film.mp4", "x/film.jpg");
    assert!(
        matches!(video_as_photo, Err(MoveError::NotMedia)),
        "{video_as_photo:?}"
    );
    let seen = library.relocation("a.jpg", "x/a.jpg");
    library.folder.write("a.jpg", b"edited since the scan");
    let before = library.files();

    let result = library.move_as(seen.clone());
    assert!(matches!(result, Err(MoveError::Changed)), "{result:?}");
    let result = library.move_one("notes.pdf", "x/notes.pdf");
    assert!(matches!(result, Err(MoveError::NotMedia)), "{result:?}");
    // Nor can a photo become something else.
    let result = library.move_one("a.jpg", "a.txt");
    assert!(matches!(result, Err(MoveError::NotMedia)), "{result:?}");

    for source in ["gone.jpg", "gone/a.jpg"] {
        let result = library.move_as(Relocation {
            source: path(source),
            ..seen.clone()
        });
        assert!(
            matches!(result, Err(MoveError::SourceMissing)),
            "{result:?}"
        );
    }
    assert_eq!(library.files(), before);
    assert!(!library.has("x"), "a refusal must not create the folder");
}

#[test]
fn forbidden_destinations_are_refused() {
    let library = Library::new(&["a.jpg"]);
    let before = library.files();
    for folder in ["what?", "CON", "end.", "x/end "] {
        let result = library.move_one("a.jpg", &format!("{folder}/a.jpg"));
        assert!(
            matches!(result, Err(MoveError::InvalidName(_))),
            "{folder}: {result:?}"
        );
    }
    let result = library.move_one("a.jpg", "what?.jpg");
    assert!(
        matches!(result, Err(MoveError::InvalidName(_))),
        "{result:?}"
    );
    for folder in [JOURNAL_FOLDER, "$RECYCLE.BIN"] {
        let result = library.move_one("a.jpg", &format!("{folder}/a.jpg"));
        assert!(
            matches!(result, Err(MoveError::ForbiddenFolder(_))),
            "{folder}: {result:?}"
        );
    }
    assert_eq!(library.files(), before);
}

#[test]
fn a_link_cannot_lead_out_of_the_library() {
    let library = Library::new(&["a.jpg"]);
    let outside = TestFolder::new();
    outside.write("b.jpg", b"b");
    library.folder.link_folder("link", outside.path());

    let result = library.move_one("a.jpg", "link/a.jpg");
    assert!(
        matches!(result, Err(MoveError::ForbiddenFolder(_))),
        "{result:?}"
    );
    let result = library.move_one("link/b.jpg", "b.jpg");
    assert!(
        matches!(result, Err(MoveError::ForbiddenFolder(_))),
        "{result:?}"
    );
    assert_eq!(outside.snapshot().len(), 1);
    assert!(library.has("a.jpg"));
}

#[test]
fn stopping_anywhere_loses_nothing_and_the_journal_agrees() {
    const NAMES: [&str; 3] = ["a.jpg", "Été/b.jpg", "c.jpg"];
    // After the intents, then after each move and after each result.
    for steps_done in 0..=2 * NAMES.len() {
        let library = Library::new(&NAMES);
        let relocations =
            NAMES.map(|name| library.relocation(name, &format!("new/{}", path(name).file_name())));
        {
            let mut journal = Journal::open(&library.root).unwrap();
            let ids = journal.plan(&relocations).unwrap().ids;
            for step in 0..steps_done {
                let (index, is_result) = (step / 2, step % 2 == 1);
                if is_result {
                    journal.settle(ids[index], &Settlement::Moved).unwrap();
                } else {
                    files::relocate(&library.root, &relocations[index]).unwrap();
                }
            }
        }
        let before = library.files();

        let recovery = recover(&library.root).unwrap();
        assert_eq!(library.files(), before, "recovery moves nothing");
        assert_eq!(recovery.moved, steps_done % 2, "stopped at {steps_done}");
        assert_eq!((recovery.uncertain, recovery.unverified), (0, 0));

        for (relocation, state) in relocations.iter().zip(library.states()) {
            let (source, destination) = (&relocation.source, &relocation.destination);
            let (kept, moved) = (
                library.has(source.as_str()),
                library.has(destination.as_str()),
            );
            assert!(kept != moved, "{source} must be at exactly one place");
            assert_eq!(state, if moved { "moved" } else { "refused" });
            let place = if moved { destination } else { source };
            assert_eq!(library.content(place.as_str()), source.as_str().as_bytes());
        }
        assert_eq!(recover(&library.root).unwrap(), Recovery::default());
    }
}

#[test]
fn recovery_is_not_fooled_by_other_files() {
    let library = Library::new(&["a.jpg", "b.jpg", "c.jpg", "x/a.jpg"]);
    let relocations =
        ["a.jpg", "b.jpg", "c.jpg"].map(|name| library.relocation(name, &format!("x/{name}")));
    Journal::open(&library.root)
        .unwrap()
        .plan(&relocations)
        .unwrap();
    // a: refused because of another file, then interrupted.
    // b: moved, then another program saved a new file at its former place.
    library.folder.rename("b.jpg", "x/b.jpg");
    library.folder.write("b.jpg", b"new file");
    // c: taken elsewhere by the user.
    library.folder.rename("c.jpg", "elsewhere.jpg");
    let before = library.files();

    let recovery = recover(&library.root).unwrap();
    let expected = Recovery {
        moved: 1,
        not_moved: 1,
        uncertain: 1,
        unverified: 0,
    };
    assert_eq!(recovery, expected);
    assert_eq!(library.states(), ["refused", "moved", "uncertain"]);
    assert_eq!(library.files(), before);
}

#[test]
fn an_interrupted_operation_is_settled_before_the_next_one() {
    let library = Library::new(&["a.jpg", "b.jpg"]);
    let first = library.relocation("a.jpg", "x/a.jpg");
    Journal::open(&library.root)
        .unwrap()
        .plan(&[first])
        .unwrap();
    library.move_one("b.jpg", "x/b.jpg").unwrap();
    assert_eq!(library.states(), ["refused", "moved"]);
    assert!(library.has("a.jpg"), "never resumed without asking");
}

#[test]
fn an_absent_disk_is_not_a_missing_photo() {
    let parent = Library::new(&["disk/a.jpg"]);
    let root = parent.root.join("disk");
    let relocation = Relocation {
        source: path("a.jpg"),
        destination: path("x/a.jpg"),
        stamp: parent.relocation("disk/a.jpg", "unused.jpg").stamp,
    };
    Journal::open(&root)
        .unwrap()
        .plan(std::slice::from_ref(&relocation))
        .unwrap();

    parent.folder.rename("disk", "unplugged");
    let result = recover(&root);
    assert!(matches!(result, Err(ArrangeError::Unreachable(_))));
    let result = move_photos(&root, &[relocation]);
    assert!(matches!(result, Err(ArrangeError::Unreachable(_))));
    assert!(!root.exists(), "nothing is created at an absent place");

    parent.folder.rename("unplugged", "disk");
    assert_eq!(recover(&root).unwrap().not_moved, 1);
    assert!(root.join("a.jpg").exists());
}

#[test]
fn a_second_instance_is_refused_and_moves_nothing() {
    let library = Library::new(&["a.jpg"]);
    let first = Journal::open(&library.root).unwrap();
    let relocation = library.relocation("a.jpg", "x/a.jpg");
    let result = move_photos(&library.root, std::slice::from_ref(&relocation));
    assert!(matches!(
        result,
        Err(ArrangeError::Journal(JournalError::InUse))
    ));
    assert!(library.has("a.jpg"));

    drop(first);
    library.move_as(relocation).unwrap();
}

#[test]
fn a_library_without_moves_stays_untouched() {
    let library = Library::new(&["a.jpg"]);
    assert_eq!(recover(&library.root).unwrap(), Recovery::default());
    let report = move_photos(&library.root, &[]).unwrap();
    assert!(report.results.is_empty() && report.operation.is_none());
    assert!(History::open(&library.root).unwrap().is_none());
    assert!(!library.has(JOURNAL_FOLDER));
}

#[test]
fn a_read_only_photo_moves_and_stays_read_only() {
    let library = Library::new(&["a.jpg"]);
    library.folder.set_read_only("a.jpg", true);
    library.move_one("a.jpg", "x/a.jpg").unwrap();
    let metadata = library.root.join("x/a.jpg").metadata().unwrap();
    assert!(metadata.permissions().readonly());
    library.folder.set_read_only("x/a.jpg", false);
}

#[test]
fn very_long_paths_are_supported() {
    let library = Library::new(&["a.jpg"]);
    let folder = [&*"é".repeat(100); 3].join("/");
    let destination = format!("{folder}/a.jpg");
    library.move_one("a.jpg", &destination).unwrap();
    assert_eq!(library.content(&destination), b"a.jpg");
}

/// On Linux, a file open in another program can be moved without harm.
#[cfg(windows)]
#[test]
fn a_photo_locked_by_another_program_stays_in_place() {
    let library = Library::new(&["a.jpg"]);
    let lock = library.folder.lock("a.jpg");
    let result = library.move_one("a.jpg", "x/a.jpg");
    assert!(matches!(result, Err(MoveError::Failed(_))), "{result:?}");
    drop(lock);
    assert_eq!(library.content("a.jpg"), b"a.jpg");
    assert_eq!(library.states(), ["refused"]);
}

#[cfg(unix)]
#[test]
fn a_place_that_cannot_be_checked_is_left_for_later() {
    let library = Library::new(&["private/a.jpg"]);
    let relocation = library.relocation("private/a.jpg", "a.jpg");
    Journal::open(&library.root)
        .unwrap()
        .plan(&[relocation])
        .unwrap();
    library.folder.set_mode("private", 0o000);
    let recovery = recover(&library.root).unwrap();
    library.folder.set_mode("private", 0o755);
    assert_eq!(recovery.unverified, 1);
    assert_eq!(recover(&library.root).unwrap().not_moved, 1);
}

#[test]
fn the_next_scan_recognises_the_moved_photo_and_ignores_the_journal() {
    let mut fixture = Fixture::new(&[]);
    let photo = TestPhoto::new(40, 30).jpeg();
    fixture.library.write("a.jpg", &photo);
    fixture.scan();
    let id = fixture.store.photo("a.jpg").id;

    let root = fixture.root.canonicalize().unwrap();
    let metadata = root.join("a.jpg").metadata().unwrap();
    let relocation = Relocation {
        source: path("a.jpg"),
        destination: path("Été/a.jpg"),
        stamp: FileStamp::new(metadata.len(), metadata.modified().unwrap()),
    };
    move_photos(&root, &[relocation]).unwrap().results[0]
        .as_ref()
        .unwrap();

    let summary = fixture.scan();
    assert_eq!((summary.processing.moved, summary.inventory.issues), (1, 0));
    assert_eq!(fixture.store.photo("Été/a.jpg").id, id);
}

impl Library {
    /// Goes back on an operation, with the photos as they are now on the disk.
    fn undo(&self, operation: i64) -> Vec<Result<(), MoveError>> {
        let moves: Vec<_> = self
            .undoable(operation)
            .into_iter()
            .map(|photo| {
                let back = self.relocation(photo.current.as_str(), photo.original.as_str());
                (photo.relocation, back)
            })
            .collect();
        undo(&self.root, operation, &moves).unwrap().results
    }

    fn history(&self) -> History {
        History::open(&self.root).unwrap().unwrap()
    }

    fn undoable(&self, operation: i64) -> Vec<Undoable> {
        self.history().undoable(operation).unwrap()
    }
}

#[test]
fn undoing_brings_everything_back() {
    let library = Library::new(&["Été/a.jpg", "Été/b.jpg", "c.jpg"]);
    let before = library.files();
    let relocations = [
        library.relocation("Été/a.jpg", "x/a.jpg"),
        // Renamed because of a name already taken.
        library.relocation("Été/b.jpg", "x/b (2).jpg"),
    ];
    let operation = move_photos(&library.root, &relocations).unwrap().operation;
    let operation = operation.unwrap();
    // The user removed the folder once it was empty.
    library.folder.remove_folder("Été");

    assert!(library.undo(operation).iter().all(Result::is_ok));
    assert_eq!(library.files(), before);

    let operations = library.history().operations(None).unwrap();
    assert_eq!(operations.len(), 2);
    let (back, forth) = (&operations[0], &operations[1]);
    assert_eq!((forth.moved, forth.undone, forth.undoes), (2, 2, None));
    assert_eq!((back.moved, back.undoes), (2, Some(operation)));
    assert_eq!(forth.source.as_deref(), Some("Été"));
    assert_eq!(back.destination.as_deref(), Some("Été"));
    // Neither twice, nor an undo itself.
    assert!(library.undoable(operation).is_empty());
    assert!(library.undoable(back.id).is_empty());
}

#[test]
fn undoing_replaces_nothing_and_can_be_finished_later() {
    let library = Library::new(&["a.jpg", "b.jpg"]);
    let relocations = ["a.jpg", "b.jpg"].map(|name| library.relocation(name, &format!("x/{name}")));
    let operation = move_photos(&library.root, &relocations).unwrap().operation;
    let operation = operation.unwrap();
    library.folder.write("a.jpg", b"another photo");

    // Latest first: b, then a.
    let results = library.undo(operation);
    assert!(results[0].is_ok());
    assert!(matches!(results[1], Err(MoveError::NameTaken)));
    assert_eq!(library.content("a.jpg"), b"another photo");
    assert_eq!(library.content("x/a.jpg"), b"a.jpg");
    let entries = library.history().entries(operation).unwrap();
    let undone: Vec<_> = entries.iter().map(|entry| entry.undone).collect();
    assert_eq!(undone, [false, true]);

    library.folder.rename("a.jpg", "other.jpg");
    assert!(library.undo(operation).iter().all(Result::is_ok));
    assert_eq!(library.content("a.jpg"), b"a.jpg");
}

#[test]
fn a_photo_moved_twice_comes_back_one_step_at_a_time() {
    let library = Library::new(&["a.jpg", "other/a.jpg"]);
    let go = |from: &str, to: &str| {
        let report = move_photos(&library.root, &[library.relocation(from, to)]).unwrap();
        assert!(report.results[0].is_ok());
        report.operation.unwrap()
    };
    let first = go("a.jpg", "x/a.jpg");
    let second = go("x/a.jpg", "y/a.jpg");
    // Another photo now has the name the first one had: not to be mixed up.
    let third = go("other/a.jpg", "x/a.jpg");
    assert!(library.undoable(first)[0].moved_again);
    assert!(!library.undoable(second)[0].moved_again);

    for operation in [third, second] {
        assert!(library.undo(operation).iter().all(Result::is_ok));
    }
    assert!(!library.undoable(first)[0].moved_again);
    assert!(library.undo(first).iter().all(Result::is_ok));
    assert_eq!(library.content("a.jpg"), b"a.jpg");
    assert_eq!(library.content("other/a.jpg"), b"other/a.jpg");
}

#[test]
fn an_interrupted_undo_is_understood() {
    let library = Library::new(&["a.jpg", "b.jpg"]);
    let relocations = ["a.jpg", "b.jpg"].map(|name| library.relocation(name, &format!("x/{name}")));
    let operation = move_photos(&library.root, &relocations).unwrap().operation;
    let operation = operation.unwrap();
    let moves: Vec<_> = library
        .undoable(operation)
        .iter()
        .map(|photo| {
            let back = library.relocation(photo.current.as_str(), photo.original.as_str());
            (photo.relocation, back)
        })
        .collect();
    // Stopped after moving the first photo, before writing the result.
    Journal::open(&library.root)
        .unwrap()
        .plan_undo(operation, &moves)
        .unwrap();
    files::relocate(&library.root, &moves[0].1).unwrap();

    let recovery = recover(&library.root).unwrap();
    assert_eq!((recovery.moved, recovery.not_moved), (1, 1));
    // Only the other photo is left to bring back.
    let left = library.undoable(operation);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].original, path("a.jpg"));
    assert!(library.undo(operation).iter().all(Result::is_ok));
    assert!(library.has("a.jpg") && library.has("b.jpg"));
}

#[test]
fn a_journal_from_before_undo_is_kept_and_updated() {
    let library = Library::new(&["x/a.jpg"]);
    let stamp = library.relocation("x/a.jpg", "unused.jpg").stamp;
    std::fs::create_dir(library.root.join(JOURNAL_FOLDER)).unwrap();
    let old = rusqlite::Connection::open(journal::path(&library.root)).unwrap();
    old.execute_batch(include_str!("journal/0001_moves.sql"))
        .unwrap();
    old.execute_batch(&format!(
        "INSERT INTO operation VALUES (1, '2026-12-27T22:43:00Z');
         INSERT INTO relocation VALUES
             (1, 1, 'a.jpg', 'x/a.jpg', {}, {}, 'moved', NULL, '2026-12-27T22:43:01Z');
         PRAGMA user_version = 1;",
        stamp.size, stamp.modified_ns
    ))
    .unwrap();
    drop(old);

    let operations = library.history().operations(None).unwrap();
    assert_eq!((operations[0].moved, operations[0].undone), (1, 0));
    assert_eq!(operations[0].started_at, "2026-12-27T22:43:00Z");
    assert!(library.undo(1).iter().all(Result::is_ok));
    assert_eq!(library.content("a.jpg"), b"x/a.jpg");
}

#[test]
fn the_history_comes_in_pages_and_can_be_read_twice_at_once() {
    let library = Library::new(&["0/a.jpg"]);
    for index in 0..25 {
        let (from, to) = (format!("{index}/a.jpg"), format!("{}/a.jpg", index + 1));
        library.move_one(&from, &to).unwrap();
    }
    let (first, second) = (library.history(), library.history());
    let latest = first.operations(None).unwrap();
    let rest = second.operations(Some(latest[19].id)).unwrap();
    assert_eq!((latest.len(), rest.len()), (20, 5));
    assert_eq!(latest[0].destination.as_deref(), Some("25"));
    assert_eq!(rest[4].source.as_deref(), Some("0"));
}

/// Moves and imports are numbered apart, but shown together.
#[test]
fn moves_and_imports_share_the_history_page_after_page() {
    let library = Library::new(&["a/photo.jpg"]);
    let mut journal = Journal::open(&library.root).unwrap();
    let there = library.relocation("a/photo.jpg", "b/photo.jpg");
    let copy = journal::PlannedCopy {
        source: "E:/new.jpg".to_owned(),
        destination: path("Import/new.jpg"),
        stamp: there.stamp,
    };
    for _ in 0..15 {
        journal.plan(std::slice::from_ref(&there)).unwrap();
        let copies = [copy.clone(), copy.clone(), copy.clone()];
        let plan = journal.plan_import(&path("Import"), &copies).unwrap();
        journal.settle_copy(plan.ids[0], Ok(())).unwrap();
        journal.settle_copy(plan.ids[1], Err("illisible")).unwrap();
    }
    drop(journal);
    // One event every minute, a move then an import.
    let connection = rusqlite::Connection::open(journal::path(&library.root)).unwrap();
    for (table, shift) in [("operation", 0), ("import", 1)] {
        let dates = format!(
            "UPDATE {table} SET started_at =
                 strftime('%Y-%m-%dT%H:%M:%SZ', '2026-12-29', '+' || (id * 2 + {shift}) || ' minutes')"
        );
        connection.execute(&dates, []).unwrap();
    }
    drop(connection);

    let history = library.history();
    let page = |operation, import| {
        let operations = history.operations(operation).unwrap();
        history::page(operations, history.imports(import).unwrap(), Vec::new())
    };
    let first = page(None, None);
    let (mut last_operation, mut last_import) = (None, None);
    for event in &first {
        match event {
            Event::Move(operation) => last_operation = Some(operation.id),
            Event::Import(import) => last_import = Some(import.id),
            Event::Correction(_) => panic!("{event:?}"),
        }
    }
    let rest = page(last_operation, last_import);
    assert_eq!((first.len(), rest.len()), (20, 10));
    let dates: Vec<_> = first
        .iter()
        .chain(&rest)
        .map(|event| match event {
            Event::Move(operation) => &operation.started_at,
            Event::Import(import) => &import.started_at,
            Event::Correction(_) => panic!("{event:?}"),
        })
        .collect();
    // Strictly: nothing twice, nothing out of order.
    assert!(dates.is_sorted_by(|one, next| one > next), "{dates:?}");

    let Event::Import(latest) = &first[0] else {
        panic!("{:?}", first[0]);
    };
    assert_eq!((latest.copied, latest.refused, latest.uncertain), (1, 1, 1));
    let files = history.imported_files(latest.id).unwrap();
    assert_eq!(files[1].reason.as_deref(), Some("illisible"));
}
