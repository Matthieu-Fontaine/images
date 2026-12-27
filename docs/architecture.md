# Architecture

What the user needs is in [cahier-des-charges.md](cahier-des-charges.md), and the acceptance criteria are in [feuille-de-route.md](feuille-de-route.md). This document records how the code is organised and why. Parts marked *(planned)* are not written yet.

## Layout

```
crates/core/   photo-core: pure domain logic (types, scan rules, date choice)
crates/app/    photo-app: everything that touches the outside world
  originals    reads the user's files, and nothing else
  arrange      moves the user's files when asked, with a journal; see plan-rangement.md
  store        SQLite index
  media        capture date, decoding, thumbnail creation; works on bytes only
  thumbnails   thumbnail files in the data folder
  scan         inventory and processing
  scanner      runs scans in the background; a scan and a move exclude each other
  web          HTTP server: JSON API, protection, embedded interface
web/           Svelte + TypeScript interface
.local/        index, thumbnails, temporary files; ignored by Git
```

`photo-app` depends on `photo-core`, never the reverse. `photo-core` does not declare any web, database or system crate, so the compiler rejects code that mixes them.

## File safety

- `clippy.toml` lists the standard library functions that can create, change, move or delete a file. Using one is a lint error unless the code carries an explicit `#[expect]` with a reason. This covers our code, not our dependencies, and does not replace review.
- A test compares contents, names and modification dates before and after a scan.
- Symbolic links are not followed. Cloud files that are not downloaded are reported, not opened. Recycle bins and other system folders are skipped.
- If the library root is unreachable, the scan is refused and the index is kept. A file that is not found is marked missing, never removed from the index.
- If no photo is found although the index knows some, the scan is refused too: an unplugged disk can leave an empty folder behind. Photos under an unreadable folder are not marked missing.

## Scan

1. **Inventory**: walk the folder. Files whose size and modification date have not changed are skipped; the others become pending. No file is opened. The whole inventory is one transaction: an interruption leaves the previous index intact.
2. **Processing**: up to four threads each read a pending file once, compute its BLAKE3 hash, date and thumbnail. A single thread writes the results to the index, one by one.
   - A photo that cannot be decoded is marked `failed` and not retried until it changes. HEIC is in that case until step 7, which must set those rows back to `pending`.
   - A photo that cannot be read (locked, changed meanwhile) stays `pending` and is listed in `scan_issue`, which each inventory empties. If the library itself has become unreachable, the scan stops.

   - A JPEG file whose end is missing is processed, since its beginning is visible, but listed as incomplete. The decoder alone would hide it. Damage in the middle of a file is not detected.
3. **Moves**, recognised while saving each result: a missing photo and a new one with the same hash are the same photo, moved or renamed. Its row keeps its identity and takes the new path. If the original is still present, the new file is a copy, not a move. A photo already known at that path keeps its own identity. A photo moved *and* modified between two scans cannot be recognised.

The date is the EXIF capture date, kept as the camera's local time. Without one, the file's modification date is used and marked as such.

Deleting only the thumbnails is not repaired by a scan yet, since the index still says the photos are done; deleting all of `.local/data` is.

A scan starts when the application opens, when a folder is chosen, and on request. A requested stop (Ctrl+C) lets the photos being read finish. After an interruption, even a crash, the inventory runs again, and only the files still pending are processed. The application's own data folder is always excluded.

## Decisions

| Topic | Choice | Rejected alternative |
|---|---|---|
| Structure | Two crates | One crate: simpler, but the separation is not enforced |
| Index | SQLite through `rusqlite` | ORM: hides the SQL |
| Folder walk | `walkdir` 2 | `walkdir` 3: complete rewrite released in December 2026, too recent |
| Hash | BLAKE3, computed by the first scan | Waiting for the duplicates feature: every photo would be read again |
| Deletion | None, and no trash: the owner fears losing photos to a mistake | Trash with a 15-day rule: designed, then set aside |
| Thumbnails | JPEG files named by hash | Stored in SQLite: very large database |
| Local data | `.local/data` and `.local/tmp`, configurable | `%LOCALAPPDATA%`: the owner prefers the project folder |
| Folder choice | Folder browser in the page | Native dialog: unusable on a headless Raspberry Pi |
| Gallery | Two tabs: timeline loaded week by week, and folders | Loading everything: slow with 100,000 photos |
| Full-size view | The original file | A reduced copy: less sharp, and more to store |
| Progress | The page asks for the status every second | Pushed events: more code on both sides for the same result |
| Folder tree | Derived from the stored paths; folders without photos are not shown | Separate folder table: a second source of truth |
| Interface | Embedded in the executable | Separate files to deploy |
| HEIC | `heic-decoder`, with a notice in the scan summary | `libheif-rs`: C libraries to install (fallback); `heic`: AGPL or commercial |
| Type checking | TypeScript 6 | TypeScript 7: support in `svelte-check` is still experimental |

A scan can rebuild everything in `.local/`.

## Network

The server listens on `127.0.0.1` only, which stops other machines but not a malicious page open in the user's browser. So every request must also name `127.0.0.1` or `localhost` as its host, and the API refuses requests that the browser attributes to another site. The content security policy forbids the page from loading anything from another server.

## API

All answers are JSON, except thumbnails. Errors have the form `{"error": "message for the user"}`.

| Request | Purpose |
|---|---|
| `GET /api/status` | Library, counts, scan progress and result of the latest scan |
| `PUT /api/library` `{"path"}` | Choose the library and scan it |
| `GET /api/disk-folders?path=` | Browse the disk to choose a folder |
| `POST /api/scan`, `POST /api/scan/stop` | Start or stop a scan |
| `GET /api/weeks`, `GET /api/folders` | Groups with their number of photos; a week is named by its Monday |
| `GET /api/photos?week=` or `?folder=` | Photos of one group |
| `GET /api/problems` | Unreadable, damaged or inaccessible files |
| `GET /api/duplicates` | Groups of identical photos, and number of photos not read yet, so not compared |
| `GET /api/duplicates/{hash}` | Copies of one group: path, size, file date |
| `GET /api/thumbnails/{hash}` | Thumbnail, cached for ever by the browser |
| `GET /api/originals/{hash}` | The photo itself, read from the library; refused if it changed since the scan |

## Interface

`web/src/App.svelte` asks for the status and chooses what to show; `components/` holds the screens; `lib/` holds what can be tested without a browser.

The timeline only draws what is on screen. `lib/layout.ts` computes the place of every photo from the number of photos per week, so the scrollbar is right before anything is loaded; the photos of a week are requested when it comes into view. The folders use the same component, `Gallery.svelte`, with a single group; `lib/folders.ts` rebuilds the tree from the list of folders that contain photos.

The duplicates come from the hashes already in the index: no file is read again to list them. The list is loaded again when a scan ends, not during it, so that groups do not move under the pointer. `lib/duplicates.ts` decides when to say that it is incomplete. Groups are drawn 100 at a time, and the copies of a group are requested when it is opened.

## Steps for the library

- [x] 1. Repository, skeleton, documentation
- [x] 2. Inventory and SQLite index
- [x] 3. Hash, date and thumbnails (JPEG, PNG)
- [x] 4. Interruption, resume, unreadable files, detection of moved photos
- [x] 5. Web API, progress, scan at startup
- [x] 6a. Interface: folder choice, progress, timeline, error list
- [x] 6a, addition: photo shown almost full screen
- [x] 6b. Interface: folders
- [ ] 7. HEIC, tried on copies of real photos. On hold until the owner has HEIC photos; until then they are listed as unsupported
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
cargo run -p photo-app                  # http://127.0.0.1:8420
cargo run -p photo-app -- scan <folder> # scan from the terminal
```

`PHOTO_DATA_DIR` replaces `.local/data`, which is relative to the current folder, and `PHOTO_PORT` replaces 8420. Set both to try a version while another one is in use: otherwise the trial would talk to the other one and change its library.

For Linux checks from WSL, set `CARGO_TARGET_DIR=$HOME/.cache/photo-manager-target` first: build files on the Windows disk are slow to access from WSL. Build the interface before a release build, because it is embedded at compile time.
