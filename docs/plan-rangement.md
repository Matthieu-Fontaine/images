# Plan for « Rangement »: moving photos between folders

**Status: approved by the owner on 27 December 2026, with the decisions below. Step 4 is written, waiting for the owner's review.** Once the feature is finished, what is worth keeping moves to [architecture.md](architecture.md) and this file is deleted.

Need: [cahier-des-charges.md](cahier-des-charges.md), « Rangement ». Acceptance criteria: [feuille-de-route.md](feuille-de-route.md#rangement). Safety rules: [CLAUDE.md](../CLAUDE.md); they win over everything below.

This is the first feature that moves the owner's files. Until now they were only read. It deletes nothing, not even an empty folder.

## Decided by the owner

| # | Question | Decision | Rejected alternative |
|---|---|---|---|
| 1 | Where can photos be selected? | In the « Dossiers » tab | Also in the timeline |
| 2 | Where can they go? | Any folder of the library, even without photos, or a new one | Existing folders only |
| 3 | What if the name is taken at the destination? | The photo stays, and a free name such as `photo (2).jpg` is offered, which the user confirms | Refuse only |
| 4 | What can be undone? | Any move of the history, even after a restart | The latest one only |
| 5 | Where is the journal? | `.photo-journal`, at the root of the library: it follows the library to the Raspberry Pi | `.local/data`: lost if that folder is deleted |
| 6 | What about `.xmp` and `.aae` files next to a photo? | They stay (rule 9), and the summary says so | Move them too, against rule 9 |

Not included: videos, moving whole folders, renaming.

## Design

### Moving without overwriting

`std::fs::rename` silently replaces the destination on Windows and Linux. Checking first leaves a gap in which another program can create the file.

`renamore` 0.3.2, `rename_exclusive`, calls `MoveFileExW` without flags on Windows and `renameat2(RENAME_NOREPLACE)` on Linux: the system itself refuses an existing destination, and refuses to move to another disk. The whole crate was read: about 40 useful lines per system. A move is a rename, so contents and dates do not change.

- Its `rename_exclusive_fallback` checks then renames: never use it. `clippy.toml` refuses both functions, and only `arrange/files.rs` is allowed the first one.
- Weak points: no release since 2023, and a build script that looks for a C compiler on Linux. Without one, moves are refused rather than unsafe. Check this on the Raspberry Pi.
- If the file system does not support it, the move is refused. Never copy then delete.

Rejected: hard link then removal of the first name (deletes a name, fails on exFAT); our own system calls (requires allowing `unsafe`); `tempfile::persist_noclobber` (a failed move deletes the file).

Before each move, the photo must be an ordinary file with the size and date known by the index: what moves is what the user saw. No folder on the way may be a link, which could lead out of the library. A missing destination folder is created, if its name is valid on both Windows and Linux.

### Journal

`<library>/.photo-journal/journal.sqlite`, separate from the index, which can be deleted and rebuilt. Created by the first move, not before. `synchronous = EXTRA` forces each commit to the disk; an exclusive lock prevents two instances of the application from working at once.

1. Write the intent for all the photos, in one commit.
2. For each photo: move it, then commit the result.

After an interruption, the disk decides, not the journal. "Yes" means a file with the size and date written in the intent:

| At the source | At the destination | Conclusion |
|---|---|---|
| yes | no | not moved |
| no | yes | moved |
| yes | yes | not moved: a rename would have emptied the source |
| no | no | uncertain: keep the row, report it |

Recovery only writes to the journal: it never moves a file, and never resumes the operation without asking. It runs when the library opens and before each operation. An unreachable library is an error, never "no" (rule 8). A file that cannot be checked leaves its row as it is, for the next time.

On Linux, folders are synced after each move. Windows offers no simple equivalent: after a power cut, the journal could announce a move that the disk has forgotten. The photo is then still at its source, and undoing says so.

### Undoing

An undo is a new operation, with source and destination exchanged: same checks, same journal, nothing overwritten. A photo edited since its move can still go back. Folders created by the move stay. Photos that cannot come back stay where they are, and the undo can be tried again.

An undo cannot itself be undone: the user moves the photos again. A photo moved several times comes back one move at a time, latest first.

### Index and requests

A scan and a move exclude each other: both take the same reservation (`Scanner::reserve`), released even after a panic. After the files, the index is updated in one transaction: photos keep their rows, so a new scan has nothing to do. If anything fails in between, a scan starts by itself and finds the photos by their content, as when they are moved in the explorer.

| Request | Purpose |
|---|---|
| `GET /api/library-folders?path=` | Folders inside this one, even without photos |
| `POST /api/moves/check` `{"folder","photos":[id]}` | For the summary: names taken, free names to offer, `.xmp` and `.aae` files left behind. Changes nothing |
| `POST /api/moves` `{"folder","photos":[{"id","name"}]}` | Moves; `name` only when the user accepted another one. Answers with what moved, and why the rest did not |
| `GET /api/history?before=` | Operations, latest first, 20 at a time |
| `GET /api/history/{id}` | Photos of one operation |
| `POST /api/history/{id}/undo` | Undoes what still can be. Answers with what came back, and why the rest did not |

The page names photos by their identifier in the index, never by a path on the disk. The folder is found on the disk first, to keep its real name: for Windows, "été" is also "Été".

### Interface

A selection stays within one folder, so that the user can see all of it. The dialog has three states: choice of the folder, summary, and result if some photos were refused. A new name is only sent for the photos the user ticked. `lib/moves.ts` and `lib/selection.ts` hold what can be tested without a browser.

### Code

```
core/portable_name       names valid on both Windows and Linux, numbered names
core/companion           which .xmp and .aae files go with a photo
core/recovery            the table above
app/arrange              operations and recovery
app/arrange/destination  folder meant by the user, what a move would do
app/arrange/journal      SQLite journal, and the updates of its format
app/arrange/history      reads the journal: operations, and what can be undone
app/arrange/files        the only code allowed to move the user's files
app/store/moves          where photos are, for the index
app/web/api/moves        requests
components/moves         selection bar, dialog, choice of the folder, history, undo
```

## Steps

Each one is shown to the owner and approved before the next.

- [x] 1. **Safe move, journal, recovery.** Tests only, nothing in the interface.
- [x] 2. **API and index**: list of possible folders, check, move, index updated without a scan. Nothing in the interface.
- [x] 3. **Interface**: selection, choice of the folder, summary, confirmation.
- [ ] 4. **History and undo.** Do not use step 3 on real photos before this one is approved.
- [ ] 5. **Full trial** on the small generated library, documentation, changelog, merge and tag `fini-rangement`.
