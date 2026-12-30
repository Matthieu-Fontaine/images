//! JSON API used by the interface.

mod faces;
mod import;
mod moves;
mod videos;

use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use photo_core::display_path::display_path;
use photo_core::media_kind::MediaKind;
use serde::{Deserialize, Serialize};

use super::AppState;
use crate::faces::AnalysisStatus;
use crate::originals;
use crate::scan::{Location, ScanError, ScanStatus};
use crate::storage::ApplicationSize;
use crate::store::{
    Duplicates, FileCounts, FolderGroup, GalleryPhoto, Group, MapPhoto, PhotoCopy, Place,
    PositionCounts, Problem, Store, StoreError,
};

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/status", get(status))
        .route("/library", put(choose_library))
        .route("/disk-folders", get(disk_folders))
        .route("/scan", post(start_scan))
        .route("/scan/stop", post(stop_scan))
        .route("/weeks", get(weeks))
        .route("/folders", get(folders))
        .route("/photos", get(photos))
        .route("/map", get(map))
        .route("/map/photos", post(photos_of_the_map))
        .route("/problems", get(problems))
        .route("/storage", get(storage))
        .route("/duplicates", get(duplicates))
        .route("/duplicates/{hash}", get(copies))
        .route("/files/{hash}", get(file_details))
        .route("/library-folders", get(moves::library_folders))
        .route("/moves", post(moves::move_photos))
        .route("/moves/check", post(moves::check))
        .route("/import", get(import::status).delete(import::forget))
        .route("/import/analysis", post(import::analyse))
        .route("/import/phones", get(import::phones))
        .route("/import/phones/{id}", get(import::introduce_phone))
        .route("/import/phones/analysis", post(import::analyse_phone))
        .route("/import/copy", post(import::copy))
        .route("/import/stop", post(import::stop))
        .route("/faces", get(faces::status))
        .route("/faces/analysis", post(faces::analyse))
        .route("/faces/analysis/stop", post(faces::stop))
        .route("/faces/groups", get(faces::list))
        .route("/faces/groups/{number}", get(faces::one))
        .route("/faces/groups/{number}/name", put(faces::rename))
        .route("/faces/groups/{number}/join", post(faces::join))
        .route("/faces/groups/{number}/remove", post(faces::take_out))
        .route("/faces/corrections/latest", get(faces::latest_correction))
        .route("/faces/corrections/{id}/undo", post(faces::undo))
        .route("/faces/photos/{hash}", get(faces::people_on))
        .route("/faces/portraits/{hash}", get(faces::portrait))
        .route("/history", get(moves::history))
        .route("/history/{id}", get(moves::operation))
        .route("/history/imports/{id}", get(moves::imported_files))
        .route("/history/{id}/undo", post(moves::undo))
        .route("/thumbnails/{hash}", get(thumbnail))
        .route("/originals/{hash}", get(original))
        .route("/videos/{hash}", get(videos::video))
        .fallback(async || ApiError::new(StatusCode::NOT_FOUND, "Adresse inconnue."))
        .with_state(state)
}

/// An error whose message is shown to the user.
#[derive(Debug)]
struct ApiError {
    status: StatusCode,
    message: String,
}

type ApiResult<T> = Result<Json<T>, ApiError>;

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    fn no_library() -> Self {
        Self::new(StatusCode::CONFLICT, "Choisissez d'abord un dossier.")
    }

    fn unreadable_folder(error: std::io::Error) -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Dossier inaccessible ({error})."),
        )
    }

    fn unreadable_history(error: crate::arrange::JournalError) -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Historique illisible : {error}."),
        )
    }

    fn busy() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "Un scan, un déplacement ou une importation est en cours. Réessayez quand il sera terminé.",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        #[derive(Serialize)]
        struct Body {
            error: String,
        }
        let body = Body {
            error: self.message,
        };
        (self.status, Json(body)).into_response()
    }
}

impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
    }
}

/// Runs blocking work (disk, index) away from the threads that answer requests,
/// so that a slow disk does not freeze the whole interface.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work).await.unwrap_or_else(|_| {
        Err(ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Erreur interne.",
        ))
    })
}

/// Queries the index about the selected library.
async fn query<T: Send + 'static>(
    state: AppState,
    read: impl FnOnce(&Store, &str) -> Result<T, StoreError> + Send + 'static,
) -> ApiResult<T> {
    blocking(move || {
        let store = state.store.lock().unwrap_or_else(PoisonError::into_inner);
        let root = store.selected_library()?.ok_or_else(ApiError::no_library)?;
        Ok(Json(read(&store, &root)?))
    })
    .await
}

/// The selected library, checked to be reachable.
fn location(state: &AppState) -> Result<Location, ApiError> {
    let root = state
        .store
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .selected_library()?
        .ok_or_else(ApiError::no_library)?;
    Location::new(Path::new(&root), &state.data_dir).map_err(|error: ScanError| {
        ApiError::new(StatusCode::SERVICE_UNAVAILABLE, error.to_string())
    })
}

#[derive(Serialize)]
struct Status {
    /// `None` until the user has chosen a folder.
    library: Option<LibraryStatus>,
    scan: ScanStatus,
    /// Shown in the menu, whatever the open tab.
    faces: AnalysisStatus,
}

#[derive(Serialize)]
struct LibraryStatus {
    root: String,
    photos: FileCounts,
    videos: FileCounts,
    missing: usize,
    problems: usize,
    positions: PositionCounts,
}

/// Polled by the interface while a scan is running.
async fn status(State(state): State<AppState>) -> ApiResult<Status> {
    blocking(move || {
        // Read first: if the scan ends just after, the interface asks again and
        // cannot miss its last photos.
        let scan = state.scanner.status();
        let faces = state.faces.status();
        let store = state.store.lock().unwrap_or_else(PoisonError::into_inner);
        let library = match store.selected_library()? {
            None => None,
            Some(root) => {
                let (photos, videos) = store.file_counts(&root)?;
                Some(LibraryStatus {
                    photos,
                    videos,
                    missing: store.missing_count(&root)?,
                    problems: store.problems(&root)?.len(),
                    positions: store.position_counts(&root)?,
                    root: display_path(&root),
                })
            }
        };
        Ok(Json(Status {
            library,
            scan,
            faces,
        }))
    })
    .await
}

/// In bytes.
#[derive(Serialize)]
struct StorageSize {
    photos: u64,
    videos: u64,
    application: ApplicationSize,
    /// Where the index is. The faces, the models and FFmpeg are beside it.
    folder: String,
}

/// Room taken on the disk by the library, and by the application for all of them.
async fn storage(State(state): State<AppState>) -> ApiResult<StorageSize> {
    blocking(move || {
        let (photos, videos) = {
            let store = state.store.lock().unwrap_or_else(PoisonError::into_inner);
            let root = store.selected_library()?.ok_or_else(ApiError::no_library)?;
            store.file_sizes(&root)?
        };
        // The index is released before going through the thumbnails.
        let application = ApplicationSize::measure(
            &state.data_dir,
            state.thumbnails.folder(),
            state.faces.faces_dir(),
        );
        Ok(Json(StorageSize {
            photos,
            videos,
            application,
            folder: std::path::absolute(&*state.data_dir)
                .map_err(ApiError::unreadable_folder)?
                .display()
                .to_string(),
        }))
    })
    .await
}

#[derive(Deserialize)]
struct ChosenLibrary {
    path: PathBuf,
}

/// Selects a folder of the disk as the library, and scans it.
async fn choose_library(
    State(state): State<AppState>,
    Json(chosen): Json<ChosenLibrary>,
) -> Result<StatusCode, ApiError> {
    blocking(move || {
        // Photos being moved belong to the library chosen until now.
        let reservation = state.scanner.reserve().ok_or_else(ApiError::busy)?;
        // A relative path would depend on where the application was started.
        if !chosen.path.is_absolute() {
            return Err(ApiError::new(
                StatusCode::BAD_REQUEST,
                "Indiquez le chemin complet du dossier.",
            ));
        }
        let location =
            Location::new(&chosen.path, &state.data_dir).map_err(|error: ScanError| {
                ApiError::new(StatusCode::BAD_REQUEST, error.to_string())
            })?;
        state
            .store
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .select_library(location.root_name())?;
        // What was new for the other library may not be for this one.
        state.importer.forget();
        // Its photos are those of the other library.
        state.faces.shut_down();
        drop(reservation);
        start(&state, location.root_name())
    })
    .await
}

async fn start_scan(State(state): State<AppState>) -> Result<StatusCode, ApiError> {
    blocking(move || {
        let selected = state
            .store
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .selected_library()?;
        start(&state, &selected.ok_or_else(ApiError::no_library)?)
    })
    .await
}

fn start(state: &AppState, root: &str) -> Result<StatusCode, ApiError> {
    if state.scanner.start(PathBuf::from(root)) {
        Ok(StatusCode::ACCEPTED)
    } else {
        Err(ApiError::busy())
    }
}

async fn stop_scan(State(state): State<AppState>) -> StatusCode {
    state.scanner.request_stop();
    StatusCode::ACCEPTED
}

async fn weeks(State(state): State<AppState>) -> ApiResult<Vec<Group>> {
    query(state, |store, root| store.weeks(root)).await
}

async fn folders(State(state): State<AppState>) -> ApiResult<Vec<FolderGroup>> {
    query(state, |store, root| store.folders(root)).await
}

async fn map(State(state): State<AppState>) -> ApiResult<Vec<MapPhoto>> {
    query(state, |store, root| store.map_photos(root)).await
}

#[derive(Deserialize)]
struct ChosenPhotos {
    photos: Vec<i64>,
}

/// Changes nothing: a POST request only because the list can be long.
async fn photos_of_the_map(
    State(state): State<AppState>,
    Json(chosen): Json<ChosenPhotos>,
) -> ApiResult<Vec<GalleryPhoto>> {
    query(state, move |store, root| {
        store.photos_by_id(root, &chosen.photos)
    })
    .await
}

async fn problems(State(state): State<AppState>) -> ApiResult<Vec<Problem>> {
    query(state, |store, root| store.problems(root)).await
}

async fn duplicates(State(state): State<AppState>) -> ApiResult<Duplicates> {
    query(state, |store, root| store.duplicates(root)).await
}

/// Copies of one group. A photo without a duplicate is not a group: the page
/// that asks for it is out of date.
async fn copies(
    State(state): State<AppState>,
    UrlPath(hash): UrlPath<String>,
) -> ApiResult<Vec<PhotoCopy>> {
    let not_found = || {
        ApiError::new(
            StatusCode::NOT_FOUND,
            "Ce fichier n'est plus en double : la liste a changé depuis son affichage.",
        )
    };
    let hash = blake3::Hash::from_hex(&hash).map_err(|_| not_found())?;
    let copies = query(state, move |store, root| store.copies(root, &hash)).await?;
    if copies.len() < 2 {
        return Err(not_found());
    }
    Ok(copies)
}

/// What the viewer tells about a file besides what the gallery already knows.
#[derive(Serialize)]
struct FileDetails {
    /// Every file with this content, itself included.
    copies: Vec<PhotoCopy>,
    place: Option<Place>,
}

async fn file_details(
    State(state): State<AppState>,
    UrlPath(hash): UrlPath<String>,
) -> ApiResult<FileDetails> {
    let not_found = || ApiError::new(StatusCode::NOT_FOUND, "Fichier introuvable.");
    let hash = blake3::Hash::from_hex(&hash).map_err(|_| not_found())?;
    let details = query(state, move |store, root| {
        Ok(FileDetails {
            copies: store.copies(root, &hash)?,
            place: store.place_taken(root, &hash)?,
        })
    })
    .await?;
    if details.copies.is_empty() {
        return Err(not_found());
    }
    Ok(details)
}

/// Exactly one of the two must be given.
#[derive(Deserialize)]
struct PhotoFilter {
    /// Date of the Monday.
    week: Option<String>,
    folder: Option<String>,
}

async fn photos(
    State(state): State<AppState>,
    Query(filter): Query<PhotoFilter>,
) -> ApiResult<Vec<GalleryPhoto>> {
    match (filter.week, filter.folder) {
        (Some(week), None) => {
            query(state, move |store, root| store.photos_of_week(root, &week)).await
        }
        (None, Some(folder)) => {
            query(state, move |store, root| {
                store.photos_of_folder(root, &folder)
            })
            .await
        }
        _ => Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Indiquez une semaine ou un dossier.",
        )),
    }
}

async fn thumbnail(
    State(state): State<AppState>,
    UrlPath(hash): UrlPath<String>,
) -> Result<Response, ApiError> {
    let not_found = || ApiError::new(StatusCode::NOT_FOUND, "Miniature introuvable.");
    // Only a real hash gets through, so the address cannot name another file.
    let hash = blake3::Hash::from_hex(&hash).map_err(|_| not_found())?;
    let content = blocking(move || state.thumbnails.read(&hash).map_err(|_| not_found())).await?;
    let headers = [
        (header::CONTENT_TYPE, "image/jpeg"),
        // The name depends on the content, so the browser can keep it for ever.
        (
            header::CACHE_CONTROL,
            "private, max-age=31536000, immutable",
        ),
    ];
    Ok((headers, content).into_response())
}

/// Sends the photo itself, read from the library, to show it full size.
///
/// It is asked for by content, not by path: the address can only designate a
/// photo of the index, and the browser can safely keep what it received.
async fn original(
    State(state): State<AppState>,
    UrlPath(hash): UrlPath<String>,
) -> Result<Response, ApiError> {
    blocking(move || {
        let not_found = || ApiError::new(StatusCode::NOT_FOUND, "Photo introuvable.");
        let hash = blake3::Hash::from_hex(&hash).map_err(|_| not_found())?;
        let (root, path) = {
            // Released before reading, so that a slow disk blocks nothing else.
            let store = state.store.lock().unwrap_or_else(PoisonError::into_inner);
            let root = store.selected_library()?.ok_or_else(ApiError::no_library)?;
            let place = store
                .place_of(&root, MediaKind::Photo, &hash)?
                .ok_or_else(not_found)?;
            (root, place.path)
        };
        let content = originals::read(Path::new(&root), &path).map_err(|reason| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                format!("Photo inaccessible : {reason}."),
            )
        })?;
        if blake3::hash(&content) != hash {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "Cette photo a été modifiée depuis le dernier scan.",
            ));
        }
        let format = image::guess_format(&content).map_err(|_| not_found())?;
        let headers = [
            (header::CONTENT_TYPE, format.to_mime_type()),
            (header::CACHE_CONTROL, "private, max-age=86400, immutable"),
        ];
        Ok((headers, content).into_response())
    })
    .await
}

#[derive(Deserialize)]
struct DiskFolderQuery {
    /// Absent to list the starting points: the disks on Windows.
    path: Option<PathBuf>,
}

#[derive(Serialize)]
struct DiskFolders {
    path: Option<String>,
    parent: Option<String>,
    folders: Vec<DiskFolder>,
}

#[derive(Serialize)]
struct DiskFolder {
    name: String,
    path: String,
}

/// Lets the user browse the disk to choose the library: a web page is not
/// allowed to know the path of a folder picked in the browser's own dialog.
async fn disk_folders(Query(query): Query<DiskFolderQuery>) -> ApiResult<DiskFolders> {
    blocking(move || {
        let Some(path) = query.path else {
            return Ok(Json(DiskFolders {
                path: None,
                parent: None,
                folders: originals::disk_roots()
                    .iter()
                    .filter_map(|root| disk_folder(root))
                    .collect(),
            }));
        };
        if !path.is_absolute() {
            return Err(ApiError::new(
                StatusCode::BAD_REQUEST,
                "Indiquez le chemin complet du dossier.",
            ));
        }
        let folders = originals::subfolders(&path).map_err(|error| {
            let message = format!("Dossier inaccessible ({error}).");
            ApiError::new(StatusCode::NOT_FOUND, message)
        })?;
        Ok(Json(DiskFolders {
            path: path.to_str().map(display_path),
            parent: path.parent().and_then(Path::to_str).map(display_path),
            folders: folders
                .iter()
                .filter_map(|path| disk_folder(path))
                .collect(),
        }))
    })
    .await
}

/// `None` for names that are not valid Unicode, which cannot be a library.
fn disk_folder(path: &Path) -> Option<DiskFolder> {
    let full = path.to_str()?;
    let name = path.file_name().map_or(Some(full), |name| name.to_str())?;
    Some(DiskFolder {
        name: name.to_owned(),
        path: display_path(full),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;
    use crate::faces::LoadFinder;
    use crate::faces::tests::FakeFinder;
    use crate::import::Importer;
    use crate::scan::Scanner;
    use crate::scan::tests::Fixture;
    use crate::test_support::TestPhoto;

    /// The whole application, without a network port.
    pub struct TestApp {
        router: Router,
        pub scanner: Arc<Scanner>,
        pub importer: Arc<Importer>,
        // Last, so that the index is closed before its folder is deleted.
        pub fixture: Fixture,
    }

    impl TestApp {
        pub fn new() -> Self {
            Self::with_finder(|| Ok(Box::new(FakeFinder)))
        }

        pub fn with_finder(load_finder: LoadFinder) -> Self {
            let fixture = Fixture::new(&[]);
            let data_dir = fixture.data.path();
            let scanner = Arc::new(Scanner::new(data_dir, || None));
            let store = Store::open(data_dir).unwrap();
            let state = AppState::new(
                store,
                Arc::clone(&scanner),
                load_finder,
                data_dir,
                &data_dir.join("visages"),
            );
            Self {
                importer: state.importer(),
                router: super::super::router(state),
                scanner,
                fixture,
            }
        }

        pub async fn send(&self, method: &str, path: &str, body: Option<Value>) -> Response {
            self.send_with(method, path, &[], body).await
        }

        pub async fn send_with(
            &self,
            method: &str,
            path: &str,
            headers: &[(&str, &str)],
            body: Option<Value>,
        ) -> Response {
            let mut request = Request::builder()
                .method(method)
                .uri(path)
                .header("host", "127.0.0.1:8420")
                .header("content-type", "application/json");
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            let request = request
                .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
                .unwrap();
            self.router.clone().oneshot(request).await.unwrap()
        }

        pub async fn json(&self, path: &str) -> Value {
            let response = self.send("GET", path, None).await;
            let status = response.status();
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            assert_eq!(
                status,
                StatusCode::OK,
                "{path}: {}",
                String::from_utf8_lossy(&body)
            );
            serde_json::from_slice(&body).unwrap()
        }

        pub async fn choose(&self, path: &Path) -> StatusCode {
            let body = json!({ "path": path });
            self.send("PUT", "/api/library", Some(body)).await.status()
        }

        pub async fn wait_for_scan(&self) {
            while self.scanner.is_running() {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        }
    }

    #[tokio::test]
    async fn the_map_shows_photos_with_a_position() {
        let app = TestApp::new();
        let library = &app.fixture.library;
        let photo = |width, date| TestPhoto::new(width, 40).taken(date);
        let old = photo(60, "2019:07:14 10:30:00").position(-10.5, 20.25);
        let recent = photo(61, "2021:07:14 10:30:00").position(48.75, 2.5);
        library.write("old.jpg", &old.jpeg());
        library.write("recent.jpg", &recent.jpeg());
        library.write("nowhere.jpg", &photo(62, "2020:07:14 10:30:00").jpeg());
        library.write("phone.heic", &recent.heic());
        app.choose(&app.fixture.root).await;
        app.wait_for_scan().await;

        let mut places = app.json("/api/map").await;
        let places = places.as_array_mut().unwrap();
        // Photos are numbered in the order of the disk, which varies.
        places.sort_by_key(|place| place["latitude"].to_string());
        let coordinates: Vec<_> = places
            .iter()
            .map(|place| (place["latitude"].as_f64(), place["longitude"].as_f64()))
            .collect();
        assert_eq!(
            coordinates,
            [(Some(-10.5), Some(20.25)), (Some(48.75), Some(2.5))]
        );

        // Most recent first; an unknown photo is left out.
        let chosen = json!({ "photos": [places[0]["id"], 999, places[1]["id"]] });
        let response = app.send("POST", "/api/map/photos", Some(chosen)).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let photos: Value = serde_json::from_slice(&body).unwrap();
        let paths = [&photos[0]["path"], &photos[1]["path"], &photos[2]];
        assert_eq!(
            paths,
            [&json!("recent.jpg"), &json!("old.jpg"), &Value::Null]
        );
    }

    #[tokio::test]
    async fn from_choosing_a_folder_to_showing_its_photos() {
        let app = TestApp::new();
        let photo = TestPhoto::new(60, 40)
            .taken("2019:07:14 10:30:00")
            .position(-10.5, 20.25)
            .jpeg();
        app.fixture.library.write("Été/a.jpg", &photo);
        app.fixture.library.write("broken.jpg", b"not a photo");
        app.fixture.library.write("Été/film.mp4", b"video");

        assert_eq!(app.json("/api/status").await["library"], Value::Null);
        let refused = app.send("GET", "/api/weeks", None).await;
        assert_eq!(refused.status(), StatusCode::CONFLICT);

        assert_eq!(app.choose(&app.fixture.root).await, StatusCode::ACCEPTED);
        app.wait_for_scan().await;

        let status = app.json("/api/status").await;
        let counts = json!({ "ready": 1, "unread": 0, "failed": 1 });
        assert_eq!(status["library"]["photos"], counts);
        let counts = json!({ "ready": 1, "unread": 0, "failed": 0 });
        assert_eq!(status["library"]["videos"], counts);
        assert_eq!(status["library"]["problems"], 1);
        let storage = app.json("/api/storage").await;
        assert_eq!(storage["photos"], photo.len() + b"not a photo".len());
        assert_eq!(storage["videos"], b"video".len());
        assert!(storage["application"]["thumbnails"].as_u64() > Some(0));
        assert!(storage["application"]["index"].as_u64() > Some(0));
        let folder = Path::new(storage["folder"].as_str().unwrap());
        assert!(folder.join("index.sqlite").is_file());
        // Numbers, never the places themselves.
        let positions = json!({ "located": 1, "located_hidden": 0, "unchecked": 0 });
        assert_eq!(status["library"]["positions"], positions);
        assert_eq!(status["scan"]["progress"], Value::Null);
        assert_eq!(status["scan"]["last"]["outcome"], "completed");

        let weeks = app.json("/api/weeks").await;
        // The video is in the week of its file: the current one.
        assert_eq!(weeks.as_array().unwrap().len(), 2);
        assert_eq!(weeks[0]["shapes"], json!([0]));
        assert_eq!(weeks[1]["key"], "2019-07-08");
        assert_eq!(weeks[1]["count"], 1);
        assert_eq!(weeks[1]["shapes"].as_array().unwrap().len(), 1);
        assert_eq!(app.json("/api/problems").await[0]["path"], "broken.jpg");

        let by_week = app.json("/api/photos?week=2019-07-08").await;
        let by_folder = app.json("/api/photos?folder=%C3%89t%C3%A9").await;
        let folder = json!([{
            "key": "Été", "count": 2, "unread": 0, "videos": 1, "cover": by_week[0]["hash"],
        }]);
        assert_eq!(app.json("/api/folders").await, folder);
        assert_eq!(by_folder[0]["is_video"], true);
        assert_eq!(by_week[0], by_folder[1]);
        assert_eq!(by_week[0]["path"], "Été/a.jpg");
        assert_eq!(by_week[0]["taken_at"], "2019-07-14T10:30:00");
        assert_eq!(by_week[0]["date_is_estimated"], false);

        let path = format!("/api/thumbnails/{}", by_week[0]["hash"].as_str().unwrap());
        let thumbnail = app.send("GET", &path, None).await;
        assert_eq!(thumbnail.headers()[header::CONTENT_TYPE], "image/jpeg");
        let content = to_bytes(thumbnail.into_body(), usize::MAX).await.unwrap();
        assert!(image::load_from_memory(&content).is_ok());
    }

    #[tokio::test]
    async fn original_is_sent_untouched_and_only_if_unchanged() {
        let app = TestApp::new();
        let photo = TestPhoto::new(60, 40).jpeg();
        app.fixture.library.write("Été/a.jpg", &photo);
        assert_eq!(app.choose(&app.fixture.root).await, StatusCode::ACCEPTED);
        app.wait_for_scan().await;
        let address = format!("/api/originals/{}", blake3::hash(&photo).to_hex());

        let response = app.send("GET", &address, None).await;
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
        let content = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(content, photo);

        let unknown = format!("/api/originals/{}", blake3::hash(b"other").to_hex());
        let response = app.send("GET", &unknown, None).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        let edited = TestPhoto::new(61, 40).jpeg();
        app.fixture.library.write("Été/a.jpg", &edited);
        let response = app.send("GET", &address, None).await;
        assert_eq!(response.status(), StatusCode::CONFLICT);

        app.fixture.library.rename("Été/a.jpg", "a.away");
        let response = app.send("GET", &address, None).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn duplicates_are_listed_and_left_untouched() {
        let app = TestApp::new();
        let photo = TestPhoto::new(60, 40).jpeg();
        let single = TestPhoto::new(61, 40).jpeg();
        app.fixture.library.write("a.jpg", &photo);
        app.fixture.library.write("Été/b.jpg", &photo);
        app.fixture.library.write("single.jpg", &single);
        let before = app.fixture.library.snapshot();
        assert_eq!(app.choose(&app.fixture.root).await, StatusCode::ACCEPTED);
        app.wait_for_scan().await;

        let hash = blake3::hash(&photo).to_hex();
        let expected = json!({
            "groups": [{
                "hash": hash.as_str(),
                "is_video": false,
                "copies": 2,
                "size": photo.len(),
                "reclaimable": photo.len(),
            }],
            "unread": 0,
        });
        assert_eq!(app.json("/api/duplicates").await, expected);
        let copies = app.json(&format!("/api/duplicates/{hash}")).await;
        assert_eq!(copies.as_array().unwrap().len(), 2);
        assert_eq!(copies[1]["path"], "Été/b.jpg");
        assert_eq!(copies[1]["size"], photo.len());

        let single = blake3::hash(&single).to_hex().to_string();
        for hash in [single.as_str(), "abc"] {
            let path = format!("/api/duplicates/{hash}");
            let response = app.send("GET", &path, None).await;
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
        }
        assert_eq!(app.fixture.library.snapshot(), before);
    }

    #[tokio::test]
    async fn the_viewer_learns_about_copies_and_place() {
        let app = TestApp::new();
        let located = TestPhoto::new(60, 40).position(48.5, -4.25).jpeg();
        let plain = TestPhoto::new(61, 40).jpeg();
        app.fixture.library.write("a.jpg", &located);
        app.fixture.library.write("Été/b.jpg", &located);
        app.fixture.library.write("plain.jpg", &plain);
        assert_eq!(app.choose(&app.fixture.root).await, StatusCode::ACCEPTED);
        app.wait_for_scan().await;

        let details = |content: &[u8]| format!("/api/files/{}", blake3::hash(content).to_hex());
        let answer = app.json(&details(&located)).await;
        assert_eq!(answer["copies"].as_array().unwrap().len(), 2);
        assert_eq!(answer["copies"][1]["path"], "Été/b.jpg");
        let place = json!({ "latitude": 48.5, "longitude": -4.25 });
        assert_eq!(answer["place"], place);

        let answer = app.json(&details(&plain)).await;
        assert_eq!(answer["copies"][0]["size"], plain.len());
        assert_eq!(answer["place"], Value::Null);
        for path in [details(b"unknown"), "/api/files/abc".to_owned()] {
            let response = app.send("GET", &path, None).await;
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
        }
    }

    #[tokio::test]
    async fn invalid_requests_are_refused() {
        let app = TestApp::new();
        let absent = app.fixture.root.join("absent");
        assert_eq!(app.choose(&absent).await, StatusCode::BAD_REQUEST);
        let relative = Path::new("photos");
        assert_eq!(app.choose(relative).await, StatusCode::BAD_REQUEST);
        assert_eq!(app.json("/api/status").await["library"], Value::Null);

        for (method, path, expected) in [
            ("POST", "/api/scan", StatusCode::CONFLICT),
            ("GET", "/api/photos", StatusCode::BAD_REQUEST),
            ("GET", "/api/unknown", StatusCode::NOT_FOUND),
            ("GET", "/api/thumbnails/abc", StatusCode::NOT_FOUND),
            (
                "GET",
                "/api/thumbnails/..%2F..%2Findex.sqlite",
                StatusCode::NOT_FOUND,
            ),
        ] {
            let response = app.send(method, path, None).await;
            assert_eq!(response.status(), expected, "{method} {path}");
        }
    }

    #[tokio::test]
    async fn every_answer_goes_through_the_protection() {
        let app = TestApp::new();
        for path in ["/", "/api/status"] {
            let response = app.send("GET", path, None).await;
            let headers = response.headers();
            assert!(headers.contains_key(header::CONTENT_SECURITY_POLICY));

            let hostile = Request::get(path)
                .header("host", "evil.example")
                .body(Body::empty())
                .unwrap();
            let response = app.router.clone().oneshot(hostile).await.unwrap();
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{path}");
        }
    }

    #[tokio::test]
    async fn disk_can_be_browsed_to_choose_a_folder() {
        let app = TestApp::new();
        app.fixture.library.write("Été/a.jpg", b"");
        app.fixture.library.write("file.txt", b"");
        assert!(!app.json("/api/disk-folders").await["folders"][0].is_null());

        let root = app.fixture.root.to_str().unwrap();
        let query = percent_encode(root);
        let listed = app.json(&format!("/api/disk-folders?path={query}")).await;
        let names: Vec<_> = listed["folders"].as_array().unwrap().iter().collect();
        assert_eq!(names.len(), 1);
        assert_eq!(names[0]["name"], "Été");
        assert!(!listed["parent"].is_null());
    }

    /// Escapes every byte, which is always valid in an address.
    pub fn percent_encode(text: &str) -> String {
        text.bytes().map(|byte| format!("%{byte:02X}")).collect()
    }
}
