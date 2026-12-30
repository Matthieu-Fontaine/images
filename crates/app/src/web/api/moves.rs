//! Requests that move photos, prepare it, or go back on it, and the history.

use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use axum::Json;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::StatusCode;
use photo_core::relative_path::RelativePath;
use serde::{Deserialize, Serialize};

use super::{ApiError, ApiResult, blocking, location};
use crate::arrange::{
    self, ArrangeError, Entry, Folder, Forecast, History, ImportedFile, MoveError, Relocation,
    Report, Undoable,
};
use crate::faces::FaceStore;
use crate::history::{self, Event};
use crate::scan::Location;
use crate::store::PhotoPlace;
use crate::web::AppState;

const UNKNOWN_PHOTO: &str = "le fichier n'est plus dans la bibliothèque";

impl From<ArrangeError> for ApiError {
    fn from(error: ArrangeError) -> Self {
        let status = match error {
            ArrangeError::Unreachable(_) => StatusCode::SERVICE_UNAVAILABLE,
            ArrangeError::Journal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self::new(status, format!("Déplacement interrompu : {error}."))
    }
}

/// `folder` comes from the page: it must stay inside the library.
fn find_folder(location: &Location, folder: &str) -> Result<Folder, ApiError> {
    let refused = |reason: String| {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            format!("Dossier refusé : {reason}."),
        )
    };
    let folder = RelativePath::new(Path::new(folder))
        .ok_or_else(|| refused("il n'est pas dans la bibliothèque".to_owned()))?;
    arrange::find_folder(location, &folder).map_err(|error| refused(error.to_string()))
}

/// Where the index says these photos are. The index is released at once: a slow
/// disk must not block the rest of the interface.
fn places(
    state: &AppState,
    location: &Location,
    ids: impl Iterator<Item = i64>,
) -> Result<Vec<Option<PhotoPlace>>, ApiError> {
    let store = state.store.lock().unwrap_or_else(PoisonError::into_inner);
    let places: Vec<_> = ids
        .map(|id| store.photo_place(location.root_name(), id))
        .collect::<Result<_, _>>()?;
    if places.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Choisissez au moins un fichier.",
        ));
    }
    Ok(places)
}

#[derive(Deserialize)]
pub struct FolderQuery {
    /// Relative to the library; absent or empty for the library itself.
    #[serde(default)]
    path: String,
}

#[derive(Serialize)]
pub struct LibraryFolders {
    path: String,
    folders: Vec<LibraryFolder>,
}

#[derive(Serialize)]
struct LibraryFolder {
    name: String,
    path: String,
}

/// Lets the user browse the library to choose where photos go. Unlike the
/// folders of the gallery, it also shows those without photos.
pub async fn library_folders(
    State(state): State<AppState>,
    Query(query): Query<FolderQuery>,
) -> ApiResult<LibraryFolders> {
    blocking(move || {
        let location = location(&state)?;
        let folder = find_folder(&location, &query.path)?;
        if folder.is_new {
            return Err(ApiError::new(
                StatusCode::NOT_FOUND,
                "Ce dossier n'existe pas.",
            ));
        }
        let folders =
            arrange::subfolders(&location, &folder.path).map_err(ApiError::unreadable_folder)?;
        Ok(Json(LibraryFolders {
            path: folder.path.to_string(),
            folders: folders
                .iter()
                .map(|path| LibraryFolder {
                    name: path.file_name().to_owned(),
                    path: path.to_string(),
                })
                .collect(),
        }))
    })
    .await
}

#[derive(Deserialize)]
pub struct CheckRequest {
    folder: String,
    photos: Vec<i64>,
}

#[derive(Serialize)]
pub struct Check {
    /// With its real name, which may differ from the one asked for by its case.
    folder: String,
    is_new: bool,
    /// In the order of the request.
    photos: Vec<PhotoCheck>,
}

#[derive(Serialize)]
struct PhotoCheck {
    id: i64,
    path: Option<String>,
    /// Why the photo would stay where it is.
    problem: Option<String>,
    /// Name to offer when the photo's own is taken.
    free_name: Option<String>,
    /// Files that go with the photo, and would be left behind.
    companions: Vec<String>,
}

impl PhotoCheck {
    fn new(id: i64, path: &RelativePath, forecast: Forecast) -> Self {
        Self {
            id,
            path: Some(path.to_string()),
            problem: forecast.problem.map(|problem| problem.to_string()),
            free_name: forecast.free_name,
            companions: forecast.companions,
        }
    }

    fn unknown(id: i64) -> Self {
        Self {
            id,
            path: None,
            problem: Some(UNKNOWN_PHOTO.to_owned()),
            free_name: None,
            companions: Vec::new(),
        }
    }
}

/// Says what a move would do, for the summary shown before confirming. Changes
/// nothing.
pub async fn check(
    State(state): State<AppState>,
    Json(request): Json<CheckRequest>,
) -> ApiResult<Check> {
    blocking(move || {
        let location = location(&state)?;
        let folder = find_folder(&location, &request.folder)?;
        let places = places(&state, &location, request.photos.iter().copied())?;

        let known: Vec<_> = places.iter().flatten().map(|place| &place.path).collect();
        // One for each known photo, in the same order.
        let mut forecasts = arrange::forecast(&location, &folder, &known)
            .map_err(ApiError::unreadable_folder)?
            .into_iter();
        let photos = request
            .photos
            .iter()
            .zip(&places)
            .map(|(id, place)| {
                place
                    .as_ref()
                    .and_then(|place| Some(PhotoCheck::new(*id, &place.path, forecasts.next()?)))
                    .unwrap_or_else(|| PhotoCheck::unknown(*id))
            })
            .collect();
        Ok(Json(Check {
            folder: folder.path.to_string(),
            is_new: folder.is_new,
            photos,
        }))
    })
    .await
}

#[derive(Deserialize)]
pub struct MoveRequest {
    folder: String,
    photos: Vec<PhotoToMove>,
}

#[derive(Deserialize)]
struct PhotoToMove {
    id: i64,
    /// Only when the user accepted another name because the photo's is taken.
    name: Option<String>,
}

#[derive(Serialize)]
pub struct MoveResult {
    folder: String,
    /// In the history. `None` if no photo could be tried.
    operation: Option<i64>,
    moved: Vec<i64>,
    refused: Vec<Refusal>,
}

#[derive(Serialize)]
struct Refusal {
    id: i64,
    path: Option<String>,
    reason: String,
}

/// Moves photos on the disk, then in the index. A photo that cannot move stays
/// where it is and is reported; the others move all the same.
pub async fn move_photos(
    State(state): State<AppState>,
    Json(request): Json<MoveRequest>,
) -> ApiResult<MoveResult> {
    blocking(move || {
        let reservation = state.scanner.reserve().ok_or_else(ApiError::busy)?;
        let location = location(&state)?;
        let folder = find_folder(&location, &request.folder)?;
        let places = places(
            &state,
            &location,
            request.photos.iter().map(|photo| photo.id),
        )?;

        let mut refused = Vec::new();
        let mut ids = Vec::new();
        let mut relocations = Vec::new();
        for (photo, place) in request.photos.iter().zip(places) {
            match plan(&folder, photo, place) {
                Ok(relocation) => {
                    ids.push(photo.id);
                    relocations.push(relocation);
                }
                Err(refusal) => refused.push(refusal),
            }
        }

        let done = arrange::move_photos(location.root(), &relocations)
            .map_err(ApiError::from)
            .and_then(|report| save(&state, &location, &ids, &relocations, report));
        // Some photos may have moved without the index knowing: a scan finds
        // them, which needs the library.
        let done = done.inspect_err(|_| {
            drop(reservation);
            state.scanner.start(PathBuf::from(location.root_name()));
        })?;
        refused.extend(done.refused);
        Ok(Json(MoveResult {
            folder: folder.path.to_string(),
            operation: done.operation,
            moved: done.moved,
            refused,
        }))
    })
    .await
}

fn plan(
    folder: &Folder,
    photo: &PhotoToMove,
    place: Option<PhotoPlace>,
) -> Result<Relocation, Refusal> {
    let refusal = |path, reason| Refusal {
        id: photo.id,
        path,
        reason,
    };
    let place = place.ok_or_else(|| refusal(None, UNKNOWN_PHOTO.to_owned()))?;
    let name = photo.name.as_deref().unwrap_or(place.path.file_name());
    let destination = folder.path.child(name).ok_or_else(|| {
        let reason = MoveError::InvalidName(name.to_owned()).to_string();
        refusal(Some(place.path.to_string()), reason)
    })?;
    Ok(Relocation {
        source: place.path,
        destination,
        stamp: place.stamp,
    })
}

struct Done {
    operation: Option<i64>,
    moved: Vec<i64>,
    refused: Vec<Refusal>,
}

/// Gives the index the new places of the photos that moved.
fn save(
    state: &AppState,
    location: &Location,
    ids: &[i64],
    relocations: &[Relocation],
    report: Report,
) -> Result<Done, ApiError> {
    let mut moved = Vec::new();
    let mut refused = Vec::new();
    for ((id, relocation), result) in ids.iter().zip(relocations).zip(report.results) {
        match result {
            Ok(()) => moved.push((*id, relocation.destination.clone())),
            Err(error) => refused.push(Refusal {
                id: *id,
                path: Some(relocation.source.to_string()),
                reason: error.to_string(),
            }),
        }
    }
    state
        .store
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .save_moved(location.root_name(), &moved)?;
    Ok(Done {
        operation: report.operation,
        moved: moved.into_iter().map(|(id, _)| id).collect(),
        refused,
    })
}

#[derive(Deserialize)]
pub struct HistoryQuery {
    /// Last move of the previous page.
    before: Option<i64>,
    /// Last import of the previous page.
    before_import: Option<i64>,
    /// Last correction of the previous page.
    before_correction: Option<i64>,
}

/// What was moved or imported, and said of the faces, latest first.
pub async fn history(
    State(state): State<AppState>,
    Query(query): Query<HistoryQuery>,
) -> ApiResult<Vec<Event>> {
    let faces_dir = state.faces.faces_dir().to_owned();
    let Json((operations, imports)) = read_history(state, move |history| {
        Ok((
            history.operations(query.before)?,
            history.imports(query.before_import)?,
        ))
    })
    .await?;
    blocking(move || {
        let corrections = FaceStore::open_existing(&faces_dir)?
            .map(|faces| faces.corrections(query.before_correction))
            .transpose()?
            .unwrap_or_default();
        Ok(Json(history::page(operations, imports, corrections)))
    })
    .await
}

/// The files of one import.
pub async fn imported_files(
    State(state): State<AppState>,
    UrlPath(id): UrlPath<i64>,
) -> ApiResult<Vec<ImportedFile>> {
    read_history(state, move |history| history.imported_files(id)).await
}

/// The photos of one operation.
pub async fn operation(
    State(state): State<AppState>,
    UrlPath(id): UrlPath<i64>,
) -> ApiResult<Vec<Entry>> {
    read_history(state, move |history| history.entries(id)).await
}

async fn read_history<T: Default + Send + 'static>(
    state: AppState,
    read: impl FnOnce(&History) -> Result<T, arrange::JournalError> + Send + 'static,
) -> ApiResult<T> {
    blocking(move || {
        let location = location(&state)?;
        let read = History::open(location.root()).and_then(|history| match history {
            Some(history) => read(&history),
            None => Ok(T::default()),
        });
        read.map(Json).map_err(ApiError::unreadable_history)
    })
    .await
}

#[derive(Serialize)]
pub struct UndoResult {
    moved: Vec<i64>,
    refused: Vec<UndoRefusal>,
}

#[derive(Serialize)]
struct UndoRefusal {
    /// Where the photo stays.
    path: String,
    reason: String,
}

/// Brings back the photos of an operation. Those that cannot come back stay
/// where they are, and can be tried again later.
pub async fn undo(
    State(state): State<AppState>,
    UrlPath(operation): UrlPath<i64>,
) -> ApiResult<UndoResult> {
    blocking(move || {
        let reservation = state.scanner.reserve().ok_or_else(ApiError::busy)?;
        let location = location(&state)?;
        let undoable = History::open(location.root())
            .and_then(|history| {
                history.map_or(Ok(Vec::new()), |history| history.undoable(operation))
            })
            .map_err(ApiError::unreadable_history)?;
        if undoable.is_empty() {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "Il n'y a plus rien à annuler dans cette opération.",
            ));
        }

        let mut refused = Vec::new();
        let mut ids = Vec::new();
        let mut moves = Vec::new();
        for photo in undoable {
            match plan_return(&state, &location, &photo)? {
                Ok((id, relocation)) => {
                    ids.push(id);
                    moves.push((photo.relocation, relocation));
                }
                Err(reason) => refused.push(UndoRefusal {
                    path: photo.current.to_string(),
                    reason: reason.to_owned(),
                }),
            }
        }

        let relocations: Vec<_> = moves.iter().map(|(_, back)| back.clone()).collect();
        let done = arrange::undo(location.root(), operation, &moves)
            .map_err(ApiError::from)
            .and_then(|report| save(&state, &location, &ids, &relocations, report))
            .inspect_err(|_| {
                drop(reservation);
                state.scanner.start(PathBuf::from(location.root_name()));
            })?;
        refused.extend(done.refused.into_iter().map(|refusal| UndoRefusal {
            path: refusal.path.unwrap_or_default(),
            reason: refusal.reason,
        }));
        Ok(Json(UndoResult {
            moved: done.moved,
            refused,
        }))
    })
    .await
}

/// The way back of a photo, or why it cannot take it.
///
/// Its size and date come from the index, not from the journal: a photo edited
/// since the move must still be able to go back.
fn plan_return(
    state: &AppState,
    location: &Location,
    photo: &Undoable,
) -> Result<Result<(i64, Relocation), &'static str>, ApiError> {
    if photo.moved_again {
        return Ok(Err(
            "le fichier a été déplacé de nouveau depuis, annulez d'abord ce déplacement",
        ));
    }
    let place = state
        .store
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .photo_at(location.root_name(), &photo.current)?;
    Ok(place
        .map(|place| {
            let back = Relocation {
                source: place.path,
                destination: photo.original.clone(),
                stamp: place.stamp,
            };
            (place.id, back)
        })
        .ok_or("le fichier n'est plus à cet endroit"))
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;
    use photo_core::inventory::JOURNAL_FOLDER;
    use serde_json::{Value, json};

    use super::*;
    use crate::test_support::TestPhoto;
    use crate::web::api::tests::{TestApp, percent_encode};

    /// Each photo has its own content, so that a mix-up would be noticed.
    async fn app_with(photos: &[&str], others: &[&str]) -> TestApp {
        let app = TestApp::new();
        for (index, photo) in photos.iter().enumerate() {
            let content = TestPhoto::new(40 + index as u32, 30).jpeg();
            app.fixture.library.write(photo, &content);
        }
        for other in others {
            app.fixture.library.write(other, b"other");
        }
        assert_eq!(app.choose(&app.fixture.root).await, StatusCode::ACCEPTED);
        app.wait_for_scan().await;
        app
    }

    fn id(app: &TestApp, path: &str) -> i64 {
        app.fixture.store.photo(path).id
    }

    async fn post(app: &TestApp, path: &str, body: Value) -> (StatusCode, Value) {
        let response = app.send("POST", path, Some(body)).await;
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    async fn rescan(app: &TestApp) -> Value {
        let response = app.send("POST", "/api/scan", None).await;
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        app.wait_for_scan().await;
        app.json("/api/status").await["scan"]["last"].clone()
    }

    fn nothing_new() -> Value {
        let none = json!({ "added": 0, "modified": 0, "moved": 0 });
        json!({ "outcome": "completed", "photos": none, "videos": none, "without_ffmpeg": 0 })
    }

    #[tokio::test]
    async fn moved_photos_are_shown_in_their_new_folder_without_a_scan() {
        let app = app_with(&["Été/a.jpg", "Été/b.jpg", "c.jpg"], &["Été/cv.pdf"]).await;
        let (a, b) = (id(&app, "Été/a.jpg"), id(&app, "Été/b.jpg"));
        let content = std::fs::read(app.fixture.root.join("Été/a.jpg")).unwrap();

        let body = json!({ "folder": "Noël/2020", "photos": [{ "id": a }, { "id": b }] });
        let (status, result) = post(&app, "/api/moves", body).await;
        assert_eq!(status, StatusCode::OK);
        let expected =
            json!({ "folder": "Noël/2020", "operation": 1, "moved": [a, b], "refused": [] });
        assert_eq!(result, expected);

        let folders = app.json("/api/folders").await;
        let counts: Vec<_> = folders
            .as_array()
            .unwrap()
            .iter()
            .map(|folder| (folder["key"].as_str().unwrap(), folder["count"].as_u64()))
            .collect();
        assert_eq!(counts, [("", Some(1)), ("Noël/2020", Some(2))]);
        assert_eq!(id(&app, "Noël/2020/a.jpg"), a);
        let moved = std::fs::read(app.fixture.root.join("Noël/2020/a.jpg")).unwrap();
        assert_eq!(moved, content);
        assert!(app.fixture.root.join("Été/cv.pdf").exists());
        assert_eq!(rescan(&app).await, nothing_new());
    }

    #[tokio::test]
    async fn the_check_changes_nothing_and_offers_a_free_name() {
        let app = app_with(&["x/a.jpg", "x/b.jpg", "to/a.jpg"], &["x/A.xmp", "x/b.AAE"]).await;
        let (a, b) = (id(&app, "x/a.jpg"), id(&app, "x/b.jpg"));
        let before = app.fixture.library.snapshot();

        let body = json!({ "folder": "to", "photos": [a, 999, b] });
        let (status, check) = post(&app, "/api/moves/check", body).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(check["is_new"], false);
        let photos = &check["photos"];
        assert_eq!(photos[0]["free_name"], "a (2).jpg");
        assert_eq!(photos[0]["companions"], json!(["A.xmp"]));
        assert_eq!(photos[1]["problem"], UNKNOWN_PHOTO);
        assert_eq!(photos[2]["path"], "x/b.jpg");
        assert_eq!(photos[2]["problem"], Value::Null);
        assert_eq!(photos[2]["companions"], json!(["b.AAE"]));
        assert_eq!(app.fixture.library.snapshot(), before);

        // Not used without the user's agreement.
        let body = json!({ "folder": "to", "photos": [{ "id": a }, { "id": 999 }] });
        let (_, result) = post(&app, "/api/moves", body).await;
        assert_eq!(result["moved"], json!([]));
        assert_eq!(result["refused"][0]["id"], 999);
        assert_eq!(result["refused"][1]["path"], "x/a.jpg");

        let body = json!({ "folder": "to", "photos": [{ "id": a, "name": "a (2).jpg" }] });
        let (_, result) = post(&app, "/api/moves", body).await;
        assert_eq!(result["moved"], json!([a]));
        assert_eq!(id(&app, "to/a (2).jpg"), a);
        assert_eq!(rescan(&app).await, nothing_new());
    }

    #[tokio::test]
    async fn a_photo_edited_since_the_scan_stays_and_the_others_move() {
        let app = app_with(&["a.jpg", "b.jpg"], &[]).await;
        let (a, b) = (id(&app, "a.jpg"), id(&app, "b.jpg"));
        let edited = TestPhoto::new(90, 30).jpeg();
        app.fixture.library.write("a.jpg", &edited);

        let body = json!({ "folder": "x", "photos": [{ "id": a }, { "id": b }] });
        let (_, result) = post(&app, "/api/moves", body).await;
        assert_eq!(result["moved"], json!([b]));
        assert_eq!(result["refused"][0]["path"], "a.jpg");
        assert_eq!(id(&app, "a.jpg"), a);
        assert_eq!(id(&app, "x/b.jpg"), b);
        let content = std::fs::read(app.fixture.root.join("a.jpg")).unwrap();
        assert_eq!(content, edited);
    }

    #[tokio::test]
    async fn nothing_moves_during_a_scan() {
        let app = app_with(&["a.jpg"], &[]).await;
        let reservation = app.scanner.reserve().unwrap();
        let body = json!({ "folder": "x", "photos": [{ "id": id(&app, "a.jpg") }] });
        let (status, _) = post(&app, "/api/moves", body.clone()).await;
        assert_eq!(status, StatusCode::CONFLICT);
        // Nor does the library change under a move.
        assert_eq!(app.choose(&app.fixture.root).await, StatusCode::CONFLICT);
        assert!(app.fixture.root.join("a.jpg").exists());

        drop(reservation);
        assert_eq!(post(&app, "/api/moves", body).await.0, StatusCode::OK);
        // Released afterwards, whatever the result.
        assert!(app.scanner.reserve().is_some());
    }

    #[tokio::test]
    async fn folders_outside_the_library_are_refused() {
        let app = app_with(&["a.jpg"], &[]).await;
        let before = app.fixture.library.snapshot();
        let photo = id(&app, "a.jpg");
        for folder in ["../x", "/x", "what?", "x/CON", JOURNAL_FOLDER] {
            let body = json!({ "folder": folder, "photos": [{ "id": photo }] });
            let (status, _) = post(&app, "/api/moves", body).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{folder}");
            let body = json!({ "folder": folder, "photos": [photo] });
            let (status, _) = post(&app, "/api/moves/check", body).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{folder}");
        }
        let body = json!({ "folder": "x", "photos": [] });
        let (status, _) = post(&app, "/api/moves", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        // A name cannot lead elsewhere either.
        let body = json!({ "folder": "x", "photos": [{ "id": photo, "name": "../b.jpg" }] });
        let (_, result) = post(&app, "/api/moves", body).await;
        assert_eq!(result["moved"], json!([]));
        assert_eq!(app.fixture.library.snapshot(), before);
    }

    #[tokio::test]
    async fn an_absent_disk_changes_nothing_in_the_index() {
        let app = TestApp::new();
        let photo = TestPhoto::new(40, 30).jpeg();
        app.fixture.library.write("disk/a.jpg", &photo);
        let root = app.fixture.root.join("disk");
        assert_eq!(app.choose(&root).await, StatusCode::ACCEPTED);
        app.wait_for_scan().await;
        let photo = id(&app, "a.jpg");

        app.fixture.library.rename("disk", "unplugged");
        let body = json!({ "folder": "x", "photos": [{ "id": photo }] });
        let (status, _) = post(&app, "/api/moves", body).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(!root.exists());
        assert!(!app.fixture.store.photo("a.jpg").missing);
    }

    #[tokio::test]
    async fn the_library_can_be_browsed_but_not_its_journal() {
        let app = app_with(&["Été/plage/a.jpg", "b.jpg"], &["Sans photo/cv.pdf"]).await;
        let body = json!({ "folder": "Été", "photos": [{ "id": id(&app, "b.jpg") }] });
        assert_eq!(post(&app, "/api/moves", body).await.0, StatusCode::OK);
        assert!(app.fixture.root.join(JOURNAL_FOLDER).exists());

        let expected = json!({ "path": "", "folders": [
            { "name": "Sans photo", "path": "Sans photo" },
            { "name": "Été", "path": "Été" },
        ]});
        assert_eq!(app.json("/api/library-folders").await, expected);
        let inside = format!("/api/library-folders?path={}", percent_encode("Été"));
        let expected = json!({ "path": "Été", "folders": [
            { "name": "plage", "path": "Été/plage" },
        ]});
        assert_eq!(app.json(&inside).await, expected);
        for (path, expected) in [
            ("absent", StatusCode::NOT_FOUND),
            ("..", StatusCode::BAD_REQUEST),
        ] {
            let address = format!("/api/library-folders?path={path}");
            let response = app.send("GET", &address, None).await;
            assert_eq!(response.status(), expected, "{path}");
        }

        // Nor chosen as a library, nor shown when choosing one.
        let journal = app.fixture.root.join(JOURNAL_FOLDER);
        assert_eq!(app.choose(&journal).await, StatusCode::BAD_REQUEST);
        let root = percent_encode(app.fixture.root.to_str().unwrap());
        let listed = app.json(&format!("/api/disk-folders?path={root}")).await;
        assert_eq!(listed["folders"].as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_move_can_be_undone_from_the_history() {
        let app = app_with(&["x/a.jpg", "x/b.jpg", "c.jpg"], &[]).await;
        assert_eq!(app.json("/api/history").await, json!([]));
        assert!(!app.fixture.root.join(JOURNAL_FOLDER).exists());
        let before = app.fixture.library.snapshot();
        let (a, b) = (id(&app, "x/a.jpg"), id(&app, "x/b.jpg"));
        let body = json!({ "folder": "to", "photos": [{ "id": a }, { "id": b }] });
        post(&app, "/api/moves", body).await;

        let history = app.json("/api/history").await;
        assert_eq!(history[0]["source"], "x");
        assert_eq!(history[0]["destination"], "to");
        assert_eq!(history[0]["moved"], 2);
        let photos = app.json("/api/history/1").await;
        assert_eq!(photos[1]["destination"], "to/b.jpg");
        assert_eq!(photos[1]["undone"], false);

        let (status, result) = post(&app, "/api/history/1/undo", Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        // The latest moved comes back first.
        assert_eq!(result, json!({ "moved": [b, a], "refused": [] }));
        assert_eq!(id(&app, "x/a.jpg"), a);
        assert_eq!(app.json("/api/history").await[1]["undone"], 2);
        let mut after = app.fixture.library.snapshot();
        after.retain(|(path, ..)| !path.to_str().unwrap().contains(JOURNAL_FOLDER));
        assert_eq!(after, before);
        assert_eq!(rescan(&app).await, nothing_new());

        for operation in [1, 2, 99] {
            let address = format!("/api/history/{operation}/undo");
            let (status, _) = post(&app, &address, Value::Null).await;
            assert_eq!(status, StatusCode::CONFLICT, "{operation}");
        }
    }

    /// As selected in the timeline, where nothing says that names differ.
    #[tokio::test]
    async fn photos_of_several_folders_move_together_and_each_goes_back() {
        let app = app_with(&["x/a.jpg", "y/a.jpg", "to/b.jpg", "c.jpg"], &[]).await;
        let before = app.fixture.library.snapshot();
        let ids = ["x/a.jpg", "y/a.jpg", "to/b.jpg", "c.jpg"].map(|path| id(&app, path));
        let [xa, ya, b, c] = ids;

        let body = json!({ "folder": "to", "photos": ids });
        let (_, check) = post(&app, "/api/moves/check", body).await;
        let photos = &check["photos"];
        assert_eq!(photos[0]["problem"], Value::Null);
        assert_eq!(photos[1]["free_name"], "a (2).jpg");
        assert_eq!(photos[2]["free_name"], Value::Null);
        assert_ne!(photos[2]["problem"], Value::Null);
        assert_eq!(app.fixture.library.snapshot(), before);

        // Without another name, the second one stays: nothing is overwritten.
        let body = json!({ "folder": "to", "photos": [{ "id": xa }, { "id": ya }, { "id": c }] });
        let (_, result) = post(&app, "/api/moves", body).await;
        assert_eq!(result["moved"], json!([xa, c]));
        assert_eq!(result["refused"][0]["path"], "y/a.jpg");

        let (_, result) = post(&app, "/api/history/1/undo", Value::Null).await;
        assert_eq!(result, json!({ "moved": [c, xa], "refused": [] }));
        assert_eq!(id(&app, "to/b.jpg"), b);
        let mut after = app.fixture.library.snapshot();
        after.retain(|(path, ..)| !path.to_str().unwrap().contains(JOURNAL_FOLDER));
        assert_eq!(after, before);
        assert_eq!(rescan(&app).await, nothing_new());
    }

    #[tokio::test]
    async fn a_video_moves_and_comes_back_like_a_photo() {
        let app = app_with(&["Été/a.jpg"], &["Été/film.MP4"]).await;
        let before = app.fixture.library.snapshot();
        let video = id(&app, "Été/film.MP4");
        let body = json!({ "folder": "Noël", "photos": [{ "id": video }] });
        let (status, answer) = post(&app, "/api/moves", body).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(answer["moved"], json!([video]));
        assert_eq!(id(&app, "Noël/film.MP4"), video);
        // The video is not read again: it would take long.
        let mut last = rescan(&app).await;
        last["without_ffmpeg"] = json!(0);
        assert_eq!(last, nothing_new());

        let undo = format!("/api/history/{}/undo", answer["operation"]);
        let (_, answer) = post(&app, &undo, json!({})).await;
        assert_eq!(answer, json!({ "moved": [video], "refused": [] }));
        let after = app.fixture.library.snapshot();
        let is_library = |path: &Path| !path.to_str().unwrap().contains(JOURNAL_FOLDER);
        let after: Vec<_> = after
            .into_iter()
            .filter(|(path, ..)| is_library(path))
            .collect();
        assert_eq!(after, before);
    }

    #[tokio::test]
    async fn an_edited_photo_goes_back_once_the_scan_knows_it() {
        let app = app_with(&["a.jpg", "b.jpg"], &[]).await;
        let body = json!({ "folder": "x", "photos": [
            { "id": id(&app, "a.jpg") }, { "id": id(&app, "b.jpg") },
        ]});
        post(&app, "/api/moves", body).await;
        let edited = TestPhoto::new(90, 30).jpeg();
        app.fixture.library.write("x/a.jpg", &edited);
        app.fixture.library.rename("x/b.jpg", "elsewhere.jpg");

        let (_, result) = post(&app, "/api/history/1/undo", Value::Null).await;
        assert_eq!(result["moved"], json!([]));
        assert_eq!(result["refused"].as_array().unwrap().len(), 2);

        rescan(&app).await;
        let (_, result) = post(&app, "/api/history/1/undo", Value::Null).await;
        assert_eq!(result["moved"].as_array().unwrap().len(), 1);
        assert_eq!(result["refused"][0]["path"], "x/b.jpg");
        let content = std::fs::read(app.fixture.root.join("a.jpg")).unwrap();
        assert_eq!(content, edited);
        // The user moved this one elsewhere: it is left there.
        assert!(app.fixture.root.join("elsewhere.jpg").exists());
    }

    #[tokio::test]
    async fn nothing_is_undone_during_a_scan() {
        let app = app_with(&["a.jpg"], &[]).await;
        let body = json!({ "folder": "x", "photos": [{ "id": id(&app, "a.jpg") }] });
        post(&app, "/api/moves", body).await;
        let reservation = app.scanner.reserve().unwrap();
        let (status, _) = post(&app, "/api/history/1/undo", Value::Null).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert!(app.fixture.root.join("x/a.jpg").exists());
        // Looking at it is always possible.
        assert_eq!(app.json("/api/history").await[0]["moved"], 1);
        drop(reservation);
    }
}
