# Plan for 0.2: duplicates and trash

**Status: approved by the owner on 27 December 2026, with the six proposals below. Paused after step 1: the owner wants moving photos between folders first.** Once 0.2 is finished, what is worth keeping moves to [architecture.md](architecture.md) and this file is deleted.

Need: [cahier-des-charges.md](cahier-des-charges.md), « Doublons » and « Corbeille ». Acceptance criteria: [feuille-de-route.md](feuille-de-route.md), 0.2. Safety rules: [CLAUDE.md](../CLAUDE.md); they win over everything below.

This is the first version that moves the owner's files. Until now they were only read.

## Decided by the owner

| # | Question | Decision | Rejected alternative |
|---|---|---|---|
| 1 | Where is the trash? | `.trash-photos`, at the root of the library | See "Trash folder" |
| 2 | Can several copies of a group be kept? | Yes, at least one. A photo may belong in two folders on purpose | Exactly one, as the requirements say literally |
| 3 | How many groups per confirmation? | One. Simple to review; bulk choices may come later if there are many groups | Choices on many groups, then one summary: long operations, needs progress and stop |
| 4 | What if the original place is taken when restoring? | Refuse, and offer a free name such as `photo (2).jpg`, which the user confirms | Refuse only |
| 5 | Can the trash be emptied before 15 days? | No | Yes, with a confirmation |
| 6 | What if no identical copy is left in the library at permanent deletion? | Not part of the group deletion: a separate warning and confirmation for each photo | Same treatment as the others |

## Scope

- Photos that were processed (`status = 'done'`), within one library. Not videos (0.5), nor photos that could not be decoded, HEIC included: the user could not see what they are deleting, and the file may not be a photo at all.
- Files next to a photo (`.xmp`, `.aae`) stay where they are (rule 9).
- Not included: near-duplicates, moving photos between folders (0.3). The move function and the journal are written so that 0.3 can use them.

## Design

### Trash folder

`<library>/.trash-photos/<operation>/<original relative path>`, for example `.trash-photos/2027-01-10T153000Z-1/2019/été/IMG_1.jpg`.

- Same disk as the photos, so a move is a rename: instant, and content and dates do not change.
- The path tells where the file came from, even without the application or its journal.
- The scan already skips folders whose name starts with `.trash-`, at any depth (`is_system_folder`), including in 0.1. Choosing this folder, or one inside it, as a library must be refused, and the folder browser must hide it.

Rejected: `.local/data` (on `C:`, while photos are on other disks); the Windows recycle bin (no 15-day rule, can empty itself, different on Linux).

### Moving without overwriting

`std::fs::rename` silently replaces the destination on Windows and Linux. Checking first leaves a gap in which another program can create the file.

Proposal: `renamore` 0.3.2, `rename_exclusive`. It calls `MoveFileExW` without flags on Windows and `renameat2(RENAME_NOREPLACE)` on Linux: the system itself refuses an existing destination, and refuses to move to another disk. Its code was read for this plan: about 40 useful lines per system.

- Never use its `rename_exclusive_fallback`, which checks then renames. Add all its functions to `clippy.toml`, since lints on `std` do not see them.
- Weak points: no release since 2023, and a build script that looks for a C compiler on Linux. Without one, moves are refused rather than unsafe. Check this on ARM64 in 0.6.
- If the file system does not support it, refuse with a clear message. Never fall back to copy and delete.

Rejected:
- Hard link then removal of the first name: standard library only, but it deletes an original's name, leaves a gap where a version just saved by another program would be lost, and fails on exFAT.
- Our own system calls: requires allowing `unsafe`.
- `tempfile::TempPath::persist_noclobber`: **dangerous**, a failed move deletes the file when the value is dropped.

### Journal

`<library>/.trash-photos/journal.sqlite`, separate from the index. The index can be deleted and rebuilt; the journal cannot. Next to the files it describes, it also follows the library to another machine. Settings: `journal_mode = DELETE`, `synchronous = EXTRA` (each commit is forced to the disk), exclusive lock while an operation runs, so that two instances of the application cannot work on the same trash.

One row per file: operation, original path, path in the trash, hash, size, modification date, state, date of each change of state. Rows are kept after a restoration or a deletion: they are the history.

Rejected: a table in the index (lost with it); a text file (we would have to write our own recovery).

Order for each file: write the intent, commit, move, write the result, commit, then update the index. On Linux, also sync both folders after the move.

After an interruption, the disk decides, not the journal. For every row not finished:

| At the original place | In the trash | Conclusion |
|---|---|---|
| yes | no | the move did not happen: cancel it |
| no | yes | the move happened: record it |
| yes | yes | another file took the original place: record the move, touch neither |
| no | no | report it, keep the row, change nothing |

This table is written for a move to the trash; a restoration is the reverse. An interrupted permanent deletion is simply reported as still in the trash if the file is there, and never resumed without asking. Recovery runs when the library opens and before each operation. An unreachable library is an error, never "no" (rule 8).

### Moving duplicates to the trash

The request names the hash, the copies to keep and the copies to discard. The server trusts none of it:

1. Refuse if a scan or another operation is running; no scan can start meanwhile. One lock for both.
2. The group in the index must be exactly "keep" + "discard", with at least one to keep. Otherwise the page is out of date: refuse and reload.
3. Read again every copy to keep, then each copy to discard, and compare their hashes with the group's. A kept copy that is absent or different refuses everything; a discarded one that differs is left alone and reported.
4. Just before each move, check that size and date are those of the file that was read.
5. Afterwards, check that the kept copies are still there. If none is, move the others back and report.

One lock also covers two requests that contradict each other (keep A, keep B): the second one finds that its copy is gone.

Then delete the discarded rows from the index: leaving them "missing" would make the scan take a later copy for the moved original. If this last write fails, recovery does it.

### Restoring

Recreate the original folder if needed, move without overwriting, then start a scan, which adds the photo to the index again. The hash is not checked first: giving a file back is always allowed.

### After 15 days

- A banner asks; nothing happens without an answer (rule 4). "Later" hides it until the next launch.
- The rule is pure logic: at least 15 × 24 hours, in UTC. A date in the future (clock changed) is not due.
- The server checks again that each file is due, unchanged, and that an identical copy remains in the library (question 6), by reading both.
- Only this code deletes a user's file. Emptied folders are removed one by one with `remove_dir`, which refuses a folder that is not empty. `remove_dir_all` is never used.

### Code

```
core/duplicates    a valid choice: at least one kept, nothing in both lists
core/trash         path in the trash, 15-day rule, recovery table
app/originals      still read-only; adds hashing of one file
app/trash          operations: discard, restore, delete
app/trash/journal  SQLite journal
app/trash/files    the only #[expect(disallowed_methods)] on the user's files
store/duplicates   groups, from the index
```

| Request | Purpose |
|---|---|
| `GET /api/duplicates` | Groups: hash, number of copies, size, space to regain; and how many photos are not read yet, so not compared |
| `GET /api/duplicates/{hash}` | Copies: path, size, date |
| `POST /api/trash` `{"hash","keep","discard"}` | Move copies to the trash |
| `GET /api/trash` | Content of the trash, with what is due |
| `POST /api/trash/restore` `{"ids"}` | Restore |
| `POST /api/trash/delete` `{"ids"}` | Delete permanently, due photos only |

Interface: two more tabs, « Doublons » and « Corbeille ». No copy is preselected.

## Steps

Each one is shown to the owner and approved before the next.

- [x] 1. **Duplicates, display only**: query, API, tab. No file is touched. Say when a scan is not finished, since groups are then incomplete. Not measured with 100,000 photos: the owner finds the small trial library sufficient.
- [ ] 2. **Safe move and journal**: `trash/files`, `trash/journal`, recovery. Tests only, nothing in the interface yet. If `renamore` disappoints on either system, stop and discuss.
- [ ] 3. **To the trash**: choice, summary, confirmation, checks.
- [ ] 4. **Trash tab and restoration.** Do not use step 3 on real photos before this one is approved.
- [ ] 5. **After 15 days**: banner, permanent deletion.
- [ ] 6. **Full trial**, measurements, documentation, changelog, version 0.2.0; tag once the owner has checked the criteria.

## Tests that matter most

In temporary folders only, on Windows and Linux:

- an existing destination is never replaced, and its content is intact;
- contents and dates are identical after a trip to the trash and back;
- stop at every point of an operation (between each commit and move), then recover: every file is still there, exactly once, and the journal agrees;
- keeping nothing, keeping a copy that has disappeared or changed, two contradictory requests: at least one copy always remains;
- a discarded copy modified after the scan stays in place;
- read-only file, file open in another program, accents, very long path, deleted original folder, unplugged library;
- index deleted: the trash is still complete and restorable;
- 14 days 23 hours is not due, 15 days is; a clock set back deletes nothing;
- a scan never shows a photo that is in the trash.

## Trying it

`D:\sample` contains no duplicates and stays read-only. Use a generated library, which contains one copy per 100 photos, with a separate port and data folder so that the application in use is not disturbed:

```powershell
cargo run --release -p photo-app --example generate_library -- .local/tmp/library 1000
$env:PHOTO_PORT = "8431"; $env:PHOTO_DATA_DIR = ".local/tmp/trial-data"
cargo run --release -p photo-app
```
