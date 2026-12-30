# Architecture

What the user needs is in [cahier-des-charges.md](cahier-des-charges.md), and the acceptance criteria are in [feuille-de-route.md](feuille-de-route.md). This document records how the code is organised and why. Parts marked *(planned)* are not written yet.

## Layout

```
crates/core/   photo-core: pure domain logic (types, scan rules, date choice)
crates/app/    photo-app: everything that touches the outside world
  originals    reads the user's files, and nothing else
  ffmpeg       asks FFmpeg about videos, if it is installed
  arrange      moves the user's files when asked, with a journal
  import       copies what is new in other folders, with the same journal
  phone        lists and reads Android phones, as a source of an import
  store        SQLite index
  models       loads the recognition models, installed apart
  photo_analysis  goes through the pixels of photos, whatever is looked for
  faces        finds and describes faces, and keeps the result in the library
  media        capture date, decoding, thumbnail creation; works on bytes only
  thumbnails   thumbnail files in the data folder
  scan         inventory and processing; in the background, excluded by a move
  web          HTTP server: JSON API, protection, embedded interface
web/           Svelte + TypeScript interface
.local/        index, thumbnails, models and names of faces of `cargo run`, temporary files; ignored by Git
```

`photo-app` depends on `photo-core`, never the reverse. `photo-core` does not declare any web, database or system crate, so the compiler rejects code that mixes them.

## Data folders

`app/folders` decides where the application keeps its own files, in four folders: `data` (index, thumbnails, phones), `visages` (faces and names), `models` and `ffmpeg`. They are together:

- in `.local`, in the project, for `cargo run`, even if the program is started from elsewhere;
- in `%LOCALAPPDATA%\photo-app` on Windows and `~/.local/share/photo-app` on Linux (or in `XDG_DATA_HOME`) for the released version (`--release`).

Never relative to the current folder: with a double click on the program it is another one, and the application would start all over again. Elsewhere in this document, `.local` stands for either. The two versions share the photos and the `.photo-journal` of each library, but neither the index nor the names. They cannot run together, since they use the same port.

The folder in use is printed at the start, and shown in the menu when pointing at "Application".

## File safety

- `clippy.toml` lists the standard library functions that can create, change, move or delete a file. Using one is a lint error unless the code carries an explicit `#[expect]` with a reason. This covers our code, not our dependencies, and does not replace review.
- A test compares contents, names and modification dates before and after a scan.
- Symbolic links are not followed. Cloud files that are not downloaded are reported, not opened. Recycle bins and other system folders are skipped.
- If the library root is unreachable, the scan is refused and the index is kept. A file that is not found is marked missing, never removed from the index.
- If no photo is found although the index knows some, the scan is refused too: an unplugged disk can leave an empty folder behind. Photos under an unreadable folder are not marked missing.

## Scan

1. **Inventory**: walk the folder. Files whose size and modification date have not changed are skipped; the others become pending. No file is opened. The whole inventory is one transaction: an interruption leaves the previous index intact.
2. **Reuse**: take what another library already knows about the pending files, without opening them. See [Folders inside one another](#folders-inside-one-another).
3. **Positions**: read the header of each photo whose position has never been looked for, in one thread, and save the answer, even "none". See [Positions](#positions).
4. **Processing**: up to four threads each read a pending file once, compute its BLAKE3 hash, date and thumbnail. A single thread writes the results to the index, one by one.
   - A photo that cannot be decoded is marked `failed` and not retried until it changes. HEIC is in that case until step 7, which must set those rows back to `pending`.
   - A photo that cannot be read (locked, changed meanwhile) stays `pending` and is listed in `scan_issue`, which each inventory empties. If the library itself has become unreachable, the scan stops.

   - A JPEG file whose end is missing is processed, since its beginning is visible, but listed as incomplete. The decoder alone would hide it. Damage in the middle of a file is not detected.
5. **Videos**: hashed one at a time, block by block, after the photos. Nothing is decoded: their date is that of the file. See [Videos](#videos).
6. **Details of the videos**: date, duration and image of each video never looked at, one at a time, if FFmpeg is installed.
7. **Moves**, recognised while saving each result: a missing photo and a new one with the same hash are the same photo, moved or renamed. Its row keeps its identity and takes the new path. If the original is still present, the new file is a copy, not a move. A photo already known at that path keeps its own identity. A photo moved *and* modified between two scans cannot be recognised.

The date is the EXIF capture date, kept as the camera's local time. Without one, the file's modification date is used and marked as such.

Deleting only the thumbnails is not repaired by a scan yet, since the index still says the photos are done; deleting all of `.local/data` is.

A scan starts when the application opens, when a folder is chosen, and on request. A requested stop (Ctrl+C) lets the photos being read finish. After an interruption, even a crash, the inventory runs again, and only the files still pending are processed. The application's own data folder is always excluded.

### Folders inside one another

Each folder that is opened is a library of its own, with its own rows and its own journal. Opening `D:\Photos`, then `D:\Photos\2019`, gives two libraries that share files. `scan/reuse` avoids reading these files twice, whichever folder was opened first.

- **Same file**: same full path, size and modification date, which is already how an inventory decides that a file has not changed. Libraries that do not contain one another are never compared.
- **What is taken**: hash, date, dimensions, position, details of a video, or the reason why the file cannot be decoded. It is saved like the result of a reading, so a file moved from the other library is recognised as moved.
- **Missing thumbnail**: a photo is read again. For a video, only FFmpeg looks at it again.
- **Rejected**: showing the inner folder as a filter of the outer library. There would be one row per file, but the gallery, the duplicates, the import and the history would all have to change.

## Positions

The place where a photo was taken comes from its EXIF block. `core/position` refuses impossible values, a missing hemisphere, and (0, 0), which devices without signal write. `app/media/position` finds the block, in HEIC files too.

- **Separate from the processing**: `position_checked` is independent from `status`. An index made before this feature is completed by the next scan without decoding the photos or making their thumbnails again.
- **Before the processing**: the count is known early, even when many photos have not been read. The price is that a new photo is opened twice.
- **Header only**: for JPEG, our own code stops at the pixels, because `kamadak-exif` reads a file without EXIF to its end. A PNG file without EXIF is still read to its end.
- **Unread files**: a file that cannot be read is listed as a problem, stays unchecked and is tried again by the next scan.
- **Changed files**: an inventory that finds a photo modified forgets its position, which is then looked for again.
- **Privacy**: positions are only sent by `/api/map` and `/api/files/{hash}`, to the page itself. Tests and generated photos use invented ones.

Photos that the application cannot display, HEIC or damaged, are counted apart. Until a photo is read, its extension decides; afterwards, whether it could be decoded.

## Map

`web/src/components/map` draws the "Carte" tab with MapLibre, loaded when the tab is first opened, then only hidden: building the map again at each visit is slow, and once in about ninety trials it did not come back, for a reason not found. Everything comes from the application, and the content policy of the page did not have to change.

- **Background**: `web/src/assets/countries.json`, 9 MB, the outlines of the countries from Natural Earth 5.1.2 (1:10 M, public domain), reduced by `scripts/build-countries.mjs`. No name and no font. Its borders are those of its authors, who show who controls a place, not who claims it.
- **Worker**: MapLibre 6 works in a second thread, whose script must be named with `setWorkerUrl` and served by the application.
- **Groups**: computed by MapLibre in the browser from `/api/map`, about 130 bytes per photo. Circles and thumbnails are HTML buttons, so they need no font and can be reached with the keyboard.
- **Clicks**: a group zooms until it splits. Photos still together at zoom 12, about 600 m apart at most in France, open in a `Gallery` beside the map. From the viewer, "Voir sur la carte" centres the map on one photo.
- **Licences**: the build writes those of the libraries in `/licences.md`, as their terms require.

Measured on the development PC with 35,000 located photos: first circles after 2.8 s, then 7 ms per frame while zooming. Not measured on the Raspberry Pi, where 9 MB must also cross the network; compressing the background (2.7 MB) is the first thing to try.

## Videos

*See [plan-videos.md](plan-videos.md). Designed for a PC; the Raspberry Pi has not been considered.* The map and the search for positions still ask for photos only.

- **Index**: videos are rows of the `photo` table, told apart by `kind`. What is missing, moved or identical follows the same rules.
- **Reading**: `originals::read_blocks`, 1 MB at a time, because a video can weigh more than the memory. A stop takes effect inside a video, which is then read again from its beginning.
- **Progress**: in bytes, since a single video can weigh as much as a thousand others.
- **Counts**: `Store::file_counts` sorts the files present on the disk, photos and videos apart, into ready, unread and failed. The page shows the first out of the sum of the three, and `lib/totals.ts` explains the difference. What a scan added is counted from what it read, not from its inventory: a scan that completes an interrupted one finds nothing new on the disk.
- **Empty files**: reported as problems. They are all identical, and would otherwise form a group of duplicates.

- **Playback**: by the browser, from `/api/videos/{hash}`. An answer holds at most 4 MB, even if the browser asked for everything: it then asks for what follows. This needs no streaming library, and memory use does not depend on the size of the video. A request without a range is refused. The size and date must be those of the index; computing the hash again would take minutes. Nothing is kept in the browser's cache (`no-store`).
- **Formats**: MOV is announced as `video/mp4`, because browsers refuse `video/quicktime` by its name. When a video does not play, the page asks for its first byte, to tell an absent disk from an unknown format.

### FFmpeg

A separate program, found in the `ffmpeg` folder of the application (or its `bin` folder, as in the Windows archive), else in the `PATH`. `PHOTO_FFMPEG_DIR` replaces the first folder. It is looked for at each scan, so installing it needs no restart.

- **Optional**: without it, the scan ends normally and says how many videos have no thumbnail. `details_checked` is separate from `status`, so the next scan with FFmpeg completes them without hashing them again.
- **Originals**: FFmpeg gets the path of the original, opens it for reading and answers through a pipe. It is never given a file to write. `-protocol_whitelist file` stops a file that is really a playlist from reaching the Internet.
- **Limits**: 60 seconds, then it is stopped; a requested stop does it at once. A video it cannot read is marked as checked, without details, until it changes.
- **Image**: taken at a tenth of the video, 3 seconds at most, since the first one is often black. It then becomes a thumbnail like that of a photo.
- **Date**: iPhones write the local time, which is preferred. Most others write universal time, converted to the time zone of the computer: a video filmed abroad can be shifted. Dates before 1990 come from a clock never set.
- **Tests**: the scan is tested with a fake reader. The test with the real FFmpeg must be asked for: `cargo test -- --ignored`.

Measured with two generated videos of 1.5 GB just written, so probably still in the system's cache: 3 GB in 2.4 s and 11 MB of memory. On a real disk, the disk sets the pace.

## Moves

The only feature that changes the place of the user's files. It moves photos and videos within the library and deletes nothing, not even an empty folder. Whole folders and renaming alone are not covered. Below, "photo" also means a video. `.xmp` and `.aae` files next to a photo stay where they are, since rule 9 protects them, and the summary says so.

The logic is split as follows:

```
core/portable_name       names valid on both Windows and Linux, numbered names
core/companion           which .xmp and .aae files go with a photo
core/recovery            what an interruption left, from what the disk shows
app/arrange              operations and recovery
app/arrange/destination  folder meant by the user, what a move would do
app/arrange/journal      SQLite journal, shared with the imports, and the updates of its format
app/folders              where the application keeps its own files
app/history              one list of the moves, the imports and what was said of the faces
app/arrange/history      reads the journal: moves and imports, and what can be undone
app/arrange/files        the only code allowed to move the user's files
app/store/moves          where photos are, for the index
app/web/api/moves        requests
```

### Moving without overwriting

`std::fs::rename` silently replaces the destination on Windows and Linux. Checking first leaves a gap in which another program can create the file.

`renamore` 0.3.2, `rename_exclusive`, calls `MoveFileExW` without flags on Windows and `renameat2(RENAME_NOREPLACE)` on Linux: the system itself refuses an existing destination, and refuses to move to another disk. The whole crate was read: about 40 useful lines per system. A move is a rename, so contents and dates do not change.

- Its `rename_exclusive_fallback` checks then renames: never use it. `clippy.toml` refuses both functions, and only `arrange/files.rs` is allowed the first one.
- Weak points: no release since 2023, and a build script that looks for a C compiler on Linux. Without one, moves are refused rather than unsafe. Check this on the Raspberry Pi.
- If the file system does not support it, the move is refused. Never copy then delete.

Rejected: hard link then removal of the first name (deletes a name, fails on exFAT); our own system calls (requires allowing `unsafe`); `tempfile::persist_noclobber` (a failed move deletes the file).

Before each move, the photo must be an ordinary file with the size and date known by the index: what moves is what the user saw. No folder on the way may be a link, which could lead out of the library. A missing destination folder is created, if its name is valid on both Windows and Linux.

### Journal

`<library>/.photo-journal/journal.sqlite`, separate from the index, which can be deleted and rebuilt. Created by the first move or import, not before. `synchronous = EXTRA` forces each commit to the disk; an exclusive lock prevents two instances of the application from working at once.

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

### Index

A scan and a move exclude each other: both take the same reservation (`Scanner::reserve`), released even after a panic. After the files, the index is updated in one transaction: photos keep their rows, so a new scan has nothing to do. If anything fails in between, a scan starts by itself and finds the photos by their content, as when they are moved in the explorer.

## Import

*See [plan-importation.md](plan-importation.md).*

```
core/import              which files must be compared by content, where each one goes, what is a copy
app/import/source        what an import needs from the place it reads: the `Source` trait, and folders
app/import/sources       places the user may choose
app/import/analysis      compares them with the library
app/import/copy          the whole operation, and recovery
app/import/files         the only code that adds files to the library
app/import/background    runs both for the page, one at a time
app/arrange/journal/imports   their part of the journal
app/store/imports        files of the library, by size
app/web/api/import       requests
```

### Analysis

- **Any place**: the analysis and the copy only know the `Source` trait, which lists and reads. There are two kinds: a folder of the computer, and a phone (see [Phone](#phone)). The trait has no function that writes, so nothing in the import can change a source.
- **Sources**: refused if one contains the library or is inside it, or if one is inside another, links included. Otherwise a file could be met twice, or be its own twin.
- **Inventory first**: the analysis starts with that of a scan, which opens no file. It then knows what was added, moved or removed since the last scan. New files stay pending until the next one.
- **Sizes, then contents**: a file whose size is met nowhere else is new, and is not read. The others are hashed whole. A file of the library that no scan has read yet is hashed too, so an unfinished scan does not give a wrong answer.
- **"Already there" is checked on the disk**: the user may erase the source because of it. The file of the library must still have the size and date of the index. One edited without changing either would not be noticed, as in a scan.
- **When in doubt, the file is new**: at worst it is copied twice, and the "Doublons" tab shows it.
- **Identical files in the sources**: the first one counts as new, in the order of the sources, then of the paths.
- **Left by Android**: folders named `.thumbnails`, and files whose name starts with `.trashed-` or `.pending-`, are set aside and counted (`core/android`), in ordinary folders too. A scan still takes them if they are in the library. Other hidden folders are imported: some applications keep real photos there.
- **Left out**: files that are neither photos nor videos are counted by extension. Empty and unreadable ones are listed as problems.
- **An unplugged disk** stops the analysis without a result, rather than announce wrong numbers.

The analysis and the copy hold the same reservation as a scan or a move. Choosing another library forgets the result.

### Copy

For each file, in this order:

1. The source must still have the size and date the analysis saw.
2. It is copied to `.photo-journal/import.part`, with its date, and forced to the disk.
3. This draft is read again, and its hash compared with that of the source.
4. It takes its final name with `rename_exclusive`, as a move does: nothing is overwritten, and a file that has its name is always whole.
5. The journal records the result.

- **Destination**: `Import 2026-12-29 14h05`, at the root of the library, or `(2)` if it exists. The folders of the source are kept. With several sources, each has a folder of its own. Names that Windows or Linux would refuse are adapted, and the journal keeps the original path.
- **Limit of the second reading**: the system may answer from its memory. It finds a faulty copy, not every faulty disk.
- **What stops everything**: a request, a full disk, a source unplugged. The rest is written as refused, with the reason. Any other error only concerns its file.
- **Interruption**: no resuming. The journal had the intent, and the disk tells which copies have their name; size and date are enough, with 2 seconds of tolerance for FAT disks. A new analysis then finds the copied files in the library. Recovery runs at the end of each scan, so when the application opens, and before each import.
- **Draft**: emptied after a failure, never deleted, and refused if it is a link.
- **No undo**: it would mean deleting.
- **Then a scan**, which receives the reservation directly. It reads the new files a third time, to keep the import independent from the index.
- **Journal**: held during the whole import, which stops a second instance, but the history cannot be read meanwhile: the page says so instead of asking.
- **History**: moves and imports are numbered apart, in their own tables. `history::page` merges them by date with the corrections of the faces, each list keeping its own order, so that a clock set back neither hides nor repeats a line. A page therefore starts after the last event *of each kind* of the previous one.

Tried with the real application: killed in the middle of a 700 MB video on Windows, and with a full disk on Linux. A real power cut was not tried.

## Phone

`app/phone` implements `Source` for an Android phone, which is not a disk: it answers requests of the MTP protocol, through `mtp-rs`. On Windows that library goes through the system, like the explorer, so there is no driver to install. On Linux it talks to the USB port itself.

- **Never writes**: `mtp-rs` can also delete, rename and send files, and has no read-only mode. `clippy.toml` refuses each of these functions, and the lower level of the library (`mtp_rs::ptp`). Unlike for the moves, no exception is allowed. Its version is exact: read the list of its public functions again at each update.
- **Files have numbers, not paths**: the listing remembers the number of each path. Before and after reading a file, its name, size and date must still be those of the listing.
- **Names** are kept as the phone gives them (`RelativePath::foreign_child`), even if Windows would refuse them. They are adapted when the place of the copy is chosen.
- **Dates** come without a time zone. They are taken for the time of the computer, summer time included, which only SQLite can tell us without one more library. Without any date, a file gets 1970: visibly wrong, unlike today's date.
- **A phone that stops answering**: 2 minutes for each request, then it is considered gone, and nothing more is asked until it is opened again. The limit is long because one folder took 40 seconds on a real phone. When the user stops, the request being answered gets 5 more seconds.
- **Open from the analysis to the end of the copy**, since the numbers of the files are only sure while it is. Unplugging it in between means analysing again.
- **Thumbnails** are not even listed: on a real phone, they were half of the images.
- **What was read is remembered** in `.local/data/phones.sqlite`, by phone, path, size and date, whether the analysis or the copy read it. The next import does not read it again, but still checks that the library has it, and does not count it in the progress. The number of folders of the latest whole listing is kept too: without it, the first search has no percentage. This file is apart from the index, so an older version of the application can still open the index. Losing it only costs time.
- **Finding phones**: the page asks for the list every 2 seconds while the choice of the source is shown. It comes from the USB ports, which only know the brand. Each new phone is then opened for a moment, to show its model and the space used; a locked one is asked again until it answers. Nothing is listed before the user asks for it.
- **One phone at a time**, always in a folder of its own name.
- **Asynchronous library**: the import works in a thread of its own, so each phone has a small runtime that runs one request after the other.
- **Name**: brand and model. `mtp-rs` does not give the name chosen by the user.
- **Tests**: the virtual phone of `mtp-rs`, a temporary folder behind the real protocol. It uses the path of Linux, even on Windows: the Windows part can only be tried with a real phone. It is not in the application itself, only in its tests.

## Faces

*See [plan-visages.md](plan-visages.md).*

```
core/face            geometry: distinct faces, frames, alignment
core/face_grouping   which faces look like the same person
app/models           reads a model and checks that it is the expected one
app/photo_analysis   goes through photos, for any recognition
app/faces/detector   finds faces, with YuNet
app/faces/recogniser describes a face with 512 numbers, with AuraFace
app/faces/store      faces.sqlite, one for all the libraries
  store/corrections  what the user says of the groups, and its undo
app/faces/analysis   which photos remain, what became of them, then the groups
app/faces/background runs it for the page, one at a time
app/faces/groups     the groups as the page shows them
app/web/api/faces    requests
components/faces     the "Visages" tab, with lib/faces.ts
```

- **Models**: two ONNX files in `.local/models`, never downloaded by the application, whose BLAKE3 hash must be the one written in the code. The hash matters: InsightFace has another model, closed to commercial use, under the same name as AuraFace.

  | File | From | Licence |
  |---|---|---|
  | `face_detection_yunet_2026may.onnx` | github.com/opencv/opencv_zoo, `models/face_detection_yunet` | MIT |
  | `glintr100.onnx` | huggingface.co/fal/AuraFace-v1 | Apache 2.0 |

  The tab gives their names, which come from the server (`NAME` in `faces/detector.rs` and `faces/recogniser.rs`): changing a model changes what is shown.

  Shipping them with the application would mean shipping their licences too.
- **Engine**: `rten` 0.24, entirely in Rust. Later versions need a more recent Rust than ours; on both models, 0.28 gave the same numbers at the same speed.
- **For each photo**: read the original, check its hash, decode it upright, look for faces in a copy reduced to 1,280 pixels, then cut each face out of the full-size photo, turned upright. Faces under 40 pixels are left out.
- **By content**: a photo moved, renamed or copied is not analysed again. An edited one is; the faces of its old version stay in the file and are no longer counted.
- **`.local/visages/faces.sqlite`** serves every library. All it says is about the content of photos: one analysed in a folder is known in the folder around it, and a name given in one is there in the other. It is apart from `.local/data` because names cannot be rebuilt: it has to be backed up, and copied to another computer. It is created by the first analysis, once the models are loaded. Nothing is written in the library. `METHOD` in `faces/store.rs` must be increased when a model or a setting changes, since descriptions given by two methods cannot be compared. Names would then have to be carried over to the new groups.
- **Library not reserved**: an analysis can take hours. Scans and moves go on meanwhile, because the place of each photo is asked for just before reading it. Photos that arrive during an analysis are left for the next one.
- **Several photos at once**: `photo_analysis::run` keeps every core but one busy, each with one photo, from reading to description. The models are kept on one core each: they can use all of them, but badly. Answers are saved by a single thread, in the order in which they are ready. Everything is done by the processor: the engine does not use the graphics card. Rejected for now: ONNX Runtime, which can, but is a C++ library to install, different on each system, for a search that is long only once.
- **Interruption**: each photo is saved in one transaction. After a stop, the photos under way are finished and kept. The next analysis only does what is missing. A photo that fails, even by a crash of the model, is listed and tried again next time; an unreachable library stops everything.
- **Opening the index** must not write when its format is up to date: the analysis is the first feature that opens it while a scan writes, and SQLite then refuses at once.
- **What the tab shows** is limited to the photos of the open library. Someone with a name who is only in others is sent without a photo: the page does not show them, but knows that the name is taken.

### Groups

Once every photo is analysed, faces that look alike get the same `group_number`. It says "probably the same person"; it is not a name.

- **Rule**: two groups are as close as their faces are on average, and the two closest are joined until none reach 0.32. Rejected: joining through a single close pair, which chains different people together.
- **Never within a photo**: two faces of one photo stay apart, even through a third. Someone who is twice in a photo (mirror, collage) has to be joined by hand.
- **Without the table of all pairs**, which would take gigabytes for 50,000 faces: the average between two groups comes from the sums of their descriptions. `group_faces` goes from each group to its closest until two are the closest of each other ("nearest-neighbour chain"). A test checks that this gives the same groups as the plain method.
- **New faces join what exists**: earlier groups keep their faces and the older number, so nothing the user has seen is shuffled. The price is that the result can depend on the order of the analyses.
- **Stopped analysis**: not grouped. The next one that reaches the end does it, even if no photo was left.

Measured with invented faces: 0.5 s for 2,500, 3 s for 5,000, 16.5 s for 10,000, then 0.1 s to add 100. The time grows a little faster than the square of the number: expect several minutes for 50,000, once.

### Names

- **A name belongs to a group number**, in the table `group_name`. No two groups have the same one, whatever the capital letters. It stays even when no photo of the group is left.
- **Two named groups are never joined by a computation**: only the user can say that two names are one person. When a named group is joined to another, the named number stays, even if it is newer. The number of a name is never given to another group.
- **Union by name**: typing the name of another group asks whether it is the same person, then moves the faces of one to the other.
- **Naming during a grouping**: `save_groups` refuses a result computed before the latest change made through another connection (`PRAGMA data_version`), and the grouping starts again. Rejected: refusing names meanwhile.

### Corrections

- **Four actions**, one row each in `correction`: a name given, changed or removed, a union, faces taken out of a group (each is then alone), and faces given to someone else.
- **Undo**: the latest first, without limit, even after a restart. `corrected_face` and `corrected_name` keep what the correction replaced. Undoing puts it back and deletes these details, but the row stays, with `undone_at`; there is no redo. Rejected: undoing any of them in any order, since a later one may depend on it.
- **History**: the corrections are shown with the moves and imports, whatever the open folder, since faces are common to all. Those made before migration 5 have no date and come last. Rejected: copying them to `.photo-journal`, which belongs to one library. Groupings made by a computation are not shown: the user did not decide them.
- **A computation never undoes a correction**: a face taken out of a group is refused by it (`refusal`), even through another group. The refusal goes when the correction is undone.
- **When groups are joined**, by the user or by a computation, the refusals of one apply to the whole. After a computation, the corrections that name the number that is gone are rewritten with the one that stays, so that they can still be undone.
- **Numbers are not reused** as long as a face, a name, a refusal or a correction holds them.
- **A name whose last face is taken out is removed**, otherwise it would stay taken with nobody behind it. Undo brings it back.
- **A photo that is gone** is neither shown nor counted after the next scan, but its faces stay in the file: the disk may be absent, or the photo in another folder. If it comes back, so do its faces and their name, without an analysis.

### Tab

- **Portraits** are cut out of the original at each request and kept by the browser only. A thumbnail is too coarse: someone at the back of a group would be ten pixels wide. The address holds the content of the photo and the frame, so what it gives never changes. The portrait of a group is a face seen clearly and large enough.
- **Order**: names first, then groups to name, the largest first. Groups of two or three photos come after a click, unless there are few groups; faces alone are folded. One opens like any group, so that it can be given a name.
- **Photos of a person** are asked for at once and arranged by week in the page. Identical copies are shown once, unlike in the timeline: the question is who is on the photo, not where the files are.
- **Faces found** arrive one by one during a search. The state of the analysis holds the largest face of the latest photo (`latest`); the page adds it to the row every 3 seconds, because each portrait means reading an original.
- **The menu follows the search** whatever the open tab: "Visages (45 %)". The percentage counts photos, and stays at 99 % while faces are grouped, whose duration is not known.

### Who is on a photo

The details beside the photo in the viewer list the people on it, from left to right. Pointing at one draws a frame on the photo; nothing is drawn otherwise. A click opens the group in the tab, where names and corrections already are. Rejected: naming in the viewer, a second way to do the same thing. Someone who is there twice is listed once, with two frames.

### Trial

On the development PC with 85 real photos: 128 faces, 23 groups and 58 faces alone, about 0.16 s per photo with a release build on 8 cores, down from 0.36 s when photos were analysed one by one.

## Decisions

| Topic | Choice | Rejected alternative |
|---|---|---|
| Structure | Two crates | One crate: simpler, but the separation is not enforced |
| Index | SQLite through `rusqlite` | ORM: hides the SQL |
| Folder walk | `walkdir` 2 | `walkdir` 3: complete rewrite released in December 2026, too recent |
| Hash | BLAKE3, computed by the first scan | Waiting for the duplicates feature: every photo would be read again |
| Deletion | None, and no trash: the owner fears losing photos to a mistake | Trash with a 15-day rule: designed, then set aside |
| Place of the journal | `.photo-journal`, at the root of the library: it follows the library to another machine | `.local/data`: lost if that folder is deleted |
| Name taken at the destination | The photo stays; a free name is offered, which the user confirms | Renaming without asking |
| Undo | Any move of the history | The latest one only |
| Thumbnails | JPEG files named by hash | Stored in SQLite: very large database |
| Local data | `.local` in the project for `cargo run`; `%LOCALAPPDATA%\photo-app`, or `~/.local/share/photo-app` on Linux, for the released version. See [Data folders](#data-folders) | A folder relative to the current one, the first choice: with a double click, everything started again. The same folder for both: trials would change the real names |
| Playback of videos | Pieces of 4 MB | Streaming the file: one more library; the whole file: too much memory |
| Details of videos | FFmpeg, installed apart and optional | Decoders in Rust: none known for all these formats |
| Folder choice | Folder browser in the page | Native dialog: unusable on a headless Raspberry Pi |
| Gallery | Two tabs: timeline loaded week by week, and folders | Loading everything: slow with 100,000 photos |
| Full-size view | The original file | A reduced copy: less sharp, and more to store |
| Search for positions | A step of the scan, on the header only | Sending photos back to `pending`: everything would be read and decoded again |
| Progress | The page asks for the status every second | Pushed events: more code on both sides for the same result |
| Background of the map | Outlines of Natural Earth, embedded | Protomaps with PMTiles: streets and towns, but gigabytes to install; possible later |
| Drawing of the map | MapLibre 6 | Our own drawing: zoom, touch and groups to write; Leaflet: slow with 550,000 points |
| Folder tree | Derived from the stored paths; folders without photos are not shown | Separate folder table: a second source of truth |
| Interface | Embedded in the executable | Separate files to deploy |
| Reading a phone | `mtp-rs` | Calling Windows ourselves: `unsafe` code, and nothing for Linux; copying the phone to the disk first: twice the space |
| Recognising faces | AuraFace, open to commercial use | Models of InsightFace: not open to it; SFace: lighter, but its training photos are not described |
| Place of the faces and names | One file, in `.local/visages` | In `.photo-journal` of each library, the first choice: names followed the photos to another computer, but a folder and the one around it knew nothing of each other |
| Portraits | Cut out of the original when shown | Kept in `.local/data`: more files to manage, for a tenth of a second each |
| Running models | `rten` | `ort`: a C++ library to ship for each system |
| HEIC | `heic-decoder`, with a notice in the scan summary | `libheif-rs`: C libraries to install (fallback); `heic`: AGPL or commercial |
| Type checking | TypeScript 6 | TypeScript 7: support in `svelte-check` is still experimental |

A scan can rebuild everything in `.local/data`, but neither `.photo-journal` nor `.local/visages`: without them the photos are safe, but the history or the names are lost. A version of the application older than this journal refuses to open it.

## Network

The server listens on `127.0.0.1` only, which stops other machines but not a malicious page open in the user's browser. So every request must also name `127.0.0.1` or `localhost` as its host, and the API refuses requests that the browser attributes to another site. The content security policy forbids the page from loading anything from another server.

## API

All answers are JSON, except thumbnails, photos and videos. Errors have the form `{"error": "message for the user"}`.

| Request | Purpose |
|---|---|
| `GET /api/status` | Library, counts of photos and videos (ready, unread, failed; photos with a position), scan progress, what the latest scan added, modified or found moved, and state of the search for faces, for the menu |
| `PUT /api/library` `{"path"}` | Choose the library and scan it |
| `GET /api/disk-folders?path=` | Browse the disk to choose a folder |
| `POST /api/scan`, `POST /api/scan/stop` | Start or stop a scan |
| `GET /api/weeks`, `GET /api/folders` | Groups with their number of files, and of videos among them; a week is named by its Monday. Each group also gives the shape of its files, in the order of `/api/photos`: the width for a height of 100, or 0 when unknown (every video). Folders also give the files not read yet, and `cover`, the hash of their latest photo |
| `GET /api/files/{hash}` | For the details in the viewer: number of copies, and position if there is one |
| `GET /api/photos?week=` or `?folder=` | Photos and videos of one group |
| `GET /api/map` | Position and hash of every photo that has one and can be displayed |
| `POST /api/map/photos` `{"photos":[id]}` | These photos, latest first. Changes nothing |
| `GET /api/problems` | Unreadable, damaged or inaccessible files |
| `GET /api/duplicates` | Groups of identical photos, and number of photos not read yet, so not compared |
| `GET /api/duplicates/{hash}` | Copies of one group: path, size, file date |
| `GET /api/library-folders?path=` | Folders inside this one, even without photos |
| `POST /api/moves/check` `{"folder","photos":[id]}` | For the summary: names taken, free names to offer, `.xmp` and `.aae` files left behind. Changes nothing |
| `POST /api/moves` `{"folder","photos":[{"id","name"}]}` | Moves; `name` only when the user accepted another one. Answers with what moved, and why the rest did not |
| `GET /api/import` | State of the import: `idle`, `analysing` with its progress, `ready` with the sources and the summary, `copying` with its progress and the folder where the files arrive, `done` with the report and what the analysis had left out, or `failed` |
| `DELETE /api/import` | Closes the latest result. Nothing happens during an analysis or a copy |
| `POST /api/import/analysis` `{"sources":[path]}` | Looks for what is new in these folders. Changes nothing |
| `GET /api/import/phones` | Phones plugged into this computer: `id` and `name` |
| `GET /api/import/phones/{id}` | `ready` with the model and the space used, or `waiting` with the reason, usually a locked phone |
| `POST /api/import/phones/analysis` `{"phone":id}` | Same as the analysis of folders, for a whole phone |
| `POST /api/import/copy` | Copies what the latest analysis found new, then scans. An analysis serves only once |
| `POST /api/import/stop` | Stops the analysis or the copy |
| `GET /api/storage` | Bytes taken on the disk by the photos, by the videos, and by the application: `thumbnails`, `index`, `faces` and `models`. `folder` is where the index is |
| `GET /api/faces` | Photos analysed and remaining, number of faces, of groups of two or more and of faces alone, and state of the analysis: `idle`, `running` with its progress and the `latest` face found, `grouping`, `done` with the report, `missing_model` with the file and the folder, or `failed`. Also `models`, the names of the one that finds faces and of the one that recognises them |
| `POST /api/faces/analysis` | Looks for faces in the photos not analysed yet, then groups them. Refused if an analysis is running |
| `POST /api/faces/analysis/stop` | Stops it after the photo being analysed |
| `GET /api/faces/groups` | Groups of the library, faces alone included, the largest first, then names that are only in others: `number`, `name`, number of photos, and `portrait` with the hash of a photo and the frame of the face |
| `GET /api/faces/groups/{number}` | Photos of a group, latest first, as in the gallery, with the `frames` of the person |
| `PUT /api/faces/groups/{number}/name` `{"name":text}` | Names a group; an empty name takes it away. Refused if another group has it |
| `POST /api/faces/groups/{number}/join` `{"into":number}` | Moves its faces to another group, which keeps its name |
| `POST /api/faces/groups/{number}/remove` `{"photos":[hash],"name":text}` | These photos do not show this person. With a name, their faces go to the group of that name, made if needed; with `null`, each is then alone |
| `GET /api/faces/corrections/latest` | The correction that can be undone, or `null`: `id`, `action` (`name`, `join`, `remove` or `give`), names `before` and `after`, number of `faces` moved, dates `made_at` (`null` if unknown) and `undone_at` |
| `POST /api/faces/corrections/{id}/undo` | Undoes it. Refused if it is not the latest |
| `GET /api/faces/photos/{hash}` | Who is on a photo, from left to right: `number` of the group, `name`, and `frames`. Empty if the photo is not analysed |
| `GET /api/faces/portraits/{hash}?left=&top=&width=&height=` | Square picture of a face, cut out of the original. The frame is in shares of the sides of the upright photo |
| `GET /api/history?before=&before_import=&before_correction=` | Moves, imports and corrections of the faces, latest first, 20 at a time. `kind` tells them apart |
| `GET /api/history/imports/{id}` | Files of one import |
| `GET /api/history/{id}` | Photos of one move |
| `POST /api/history/{id}/undo` | Undoes what still can be. Answers with what came back, and why the rest did not |
| `GET /api/thumbnails/{hash}` | Thumbnail, cached for ever by the browser |
| `GET /api/originals/{hash}` | The photo itself, read from the library; refused if it changed since the scan |
| `GET /api/videos/{hash}` with `Range` | A piece of the video, 4 MB at most; refused if it changed since the scan |

The page names photos by their identifier in the index, never by a path on the disk. The folder is found on the disk first, to keep its real name: for Windows, "été" is also "Été".

## Interface

`web/src/App.svelte` asks for the status and chooses what to show; `components/` holds the screens, one folder for each feature, and `components/layout/` what they share: the sidebar, the header of a screen (`ViewHeader.svelte`) and the icons, drawn in `Icon.svelte` rather than taken from a library. `lib/` holds what can be tested without a browser. The colours are variables at the top of `app.css`; a component never names a colour of its own, except over a photo. The fonts are those of the system.

The card of the library, under the menu, gives the room taken on the disk. The photos and the videos come from the index: every file present, copies included. The application (`app/storage`) goes through its own folders, which is too long to be asked for with the status: the page asks at the start, when the files may have changed, when a task starts or ends, and every minute meanwhile. The journal in the library is left out: a few tens of kilobytes.

Work under way is shown in the same way everywhere: a ring around the icon (`Working.svelte`, in the menu and on the card of the library) and a light on the bar (`ProgressBar.svelte`). Both stand still when the system asks for less motion.

The page asks for the status every five seconds, every second while the library is in use. When nothing answers, `send()` in `lib/api.ts` throws `NoAnswer`, and the light at the bottom of the menu (`RunningLight.svelte`) turns red. An error the application did send is not a stopped application: it stays in the banner. The banner also says that nothing answers when the menu is not on screen, or when a command got no answer.

The timeline only draws what is on screen. `lib/layout.ts` computes the place of every photo from the shapes sent with the weeks, so the scrollbar is right before anything is loaded; the photos of a week are requested when it comes into view.

- **Whole photos**: a row is stretched to the width of the page, so photos keep their proportions and nothing is cropped. A video has no known shape: it is drawn as 16:9, and cropped if it is not.
- **Short weeks** stand side by side when they fit, with their own titles.
- **Dates**: `lib/rail.ts` gives every year with photos the same height in the rail on the right, whatever its number of photos. A rail in proportion to the photos would leave no room for quiet years. It can be used with the keyboard.
- **Preferences**: size of the photos and details of the viewer, in `lib/preferences.svelte.ts`. The browser keeps them (`localStorage`), not the server.

The folders use the same component, `Gallery.svelte`, with a single group; `lib/folders.ts` rebuilds the tree from the list of folders that contain photos. That list includes the photos not read yet: a first scan lasts long, and a folder absent until its turn comes looks forgotten. A folder without a photo of its own borrows the cover of its subfolders.

The viewer (`PhotoViewer.svelte`) shows the neighbours of a photo and its details. It goes to a folder, the map, the duplicates or a person through `lib/navigation.ts`, a Svelte context set by `App.svelte`: the viewer is deep in three screens, and passing functions through each of them would say nothing more.

The duplicates come from the hashes already in the index: no file is read again to list them. The list is loaded again when a scan ends, not during it, so that groups do not move under the pointer. `lib/duplicates.ts` decides when to say that it is incomplete. Groups are drawn 100 at a time, and each asks for its copies when it is drawn: seeing where they are is the purpose of the screen.

Photos are selected in a folder or in the timeline, or moved one by one from the viewer. `MoveControls.svelte` holds what they share: the floating bar, the move, and its undo. It gets the rest from `lib/arranging.ts`, a context set by `App.svelte` like the navigation. What was just done is kept there, so that the undo is still offered when the viewer closes.

- **In a folder**, the selection stays within it, so that the user can see all of it.
- **In the timeline**, it can span weeks, folders and kinds of files, so part of it is often out of sight. The summary before a move therefore lists every folder the files would leave, from the paths the server gives, not from those the page loaded earlier. For the same reason Shift+click stays within a week, and a week can be selected whole but not the entire timeline. `App.svelte` keeps the selection, which survives a visit to another screen.
- **In the viewer**, a photo that leaves the open folder gives way to the one that took its place, and the viewer closes when none is left. In the timeline and on the map it stays, with its new folder. The dialogs are inside the one of the viewer, or they would be under it: the viewer must ignore their clicks and keys. The gallery also loads again the group of the photo shown, which can be far from what is on screen behind.

The dialog has three states: choice of the folder, summary, and result if some photos were refused. A new name is only sent for the photos the user ticked. `lib/moves.ts` and `lib/selection.ts` hold what can be tested without a browser. The history is drawn the same way as the duplicates, 20 events at a time; `HistoryLine.svelte` draws a move, an import or a correction, which has no list of files to open.

The "Importer" tab shows the state kept by the server, so an import goes on when another tab is open or the page is loaded again; the name of the tab then gives the progress. `App.svelte` asks for that state before the one of the scan: a copy that has just ended has already started its scan, and the gallery is loaded again when both are over. `ImportProgress.svelte` draws one bar for the whole and one for the file being read, since a video can take minutes. The server only gives bytes; `lib/pace.ts` works out the pace over the last 10 seconds and the time left. The chosen folders are kept by the page only. The user may erase the source because of the result, so it repeats what was left out. `DiskBrowser.svelte` is shared with the choice of the library. `lib/import.ts` holds what can be tested without a browser.

## Steps for the library

- [x] 1. Repository, skeleton, documentation
- [x] 2. Inventory and SQLite index
- [x] 3. Hash, date and thumbnails (JPEG, PNG)
- [x] 4. Interruption, resume, unreadable files, detection of moved photos
- [x] 5. Web API, progress, scan at startup
- [x] 6a. Interface: folder choice, progress, timeline, error list
- [x] 6a, addition: photo shown almost full screen
- [x] 6b. Interface: folders
- [ ] 7. HEIC, tried on copies of real photos. Until then they are listed as unsupported, but their positions are counted
- [x] 8. Generated set of 100,000 files, measurements
- [x] 8, end: criteria checked by the owner, tag `v0.1.0`

## Measurements

Library feature (`v0.1.0`), December 2026, on a PC with an i7-9700K and an SSD. Not measured on the Raspberry Pi yet.

| 100,000 generated photos | Goal | Measured |
|---|---|---|
| Gallery shown, once indexed | under 1 s | 0.2 s |
| Scrolling | smooth | 7.6 ms per frame (median), 14 ms at worst |
| New scan without change | under 2 min | 4 s |
| Server memory at rest | under 300 MB | 11 MB |
| Interface during a scan | usable | list of weeks in 7 ms, 115 ms at worst |
| First scan | none | 10 min 22 s, 33 MB of memory |
| Index | none | 40 MB, plus thumbnails |

The generated photos are small (640 × 480), so they measure the effect of the number of photos, not of their size. On 82 real photos already in the system's cache, the first scan took 1.7 s, about 20 ms per photo, and 142 MB of memory. Reading a slow disk comes on top.

For small photos, most of the first scan goes into writing thumbnails, partly because each is forced to the disk before it gets its final name. This stays: a scan does not repair a thumbnail damaged by a power cut, and the cost is small next to decoding a real photo.

To measure again, from the root, after building the interface:

```sh
cargo build --release -p photo-app --bins --examples
target/release/examples/generate_library .local/tmp/library 100000   # about 6 GB
node scripts/measure.mjs target/release/photo-app .local/tmp/library .local/tmp/measure-data
```

On Windows, add `.exe` to the path given to `measure.mjs`. Both refuse to use a folder that already exists. Gallery and scrolling were measured separately, in headless Edge.

## Commands

```sh
# Interface (from web/)
npm ci
npm run check
npm test
npm run build
npm run dev      # with the Rust application running, updates the page at each change

# Rust (from the root)
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --workspace -- --ignored    # with FFmpeg and the models of the faces installed
cargo run -p photo-app                  # http://127.0.0.1:8420
cargo run -p photo-app -- scan <folder> # scan from the terminal
```

`PHOTO_DATA_DIR` replaces the `data` folder, and faces then go to its `visages` folder; `PHOTO_PORT` replaces 8420, and `PHOTO_FFMPEG_DIR` replaces the `ffmpeg` folder. Set the first two to try a version while another one is in use: otherwise the trial would talk to the other one and change its library.

For Linux checks from WSL, set `CARGO_TARGET_DIR=$HOME/.cache/photo-manager-target` first: build files on the Windows disk are slow to access from WSL. Build the interface before a release build, because it is embedded at compile time.
