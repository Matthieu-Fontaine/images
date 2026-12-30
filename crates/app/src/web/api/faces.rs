//! Requests about the faces found in photos.

use std::collections::HashMap;
use std::sync::PoisonError;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use photo_core::media_kind::MediaKind;
use serde::{Deserialize, Serialize};

use super::{ApiError, ApiResult, blocking, location};
use crate::faces::{
    AnalysisStatus, Area, Correction, DETECTOR, FaceCounts, FaceGroup, FaceStore, FaceStoreError,
    Person, RECOGNISER, clean_name, counts, groups, people,
};
use crate::store::GalleryPhoto;
use crate::web::AppState;
use crate::{media, originals};

impl From<FaceStoreError> for ApiError {
    fn from(error: FaceStoreError) -> Self {
        let status = match error {
            FaceStoreError::NameTaken(_)
            | FaceStoreError::NoLongerInGroup
            | FaceStoreError::NotTheLatest => StatusCode::CONFLICT,
            FaceStoreError::UnknownGroup => StatusCode::NOT_FOUND,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let message = error.to_string();
        let mut letters = message.chars();
        let first = letters.next().map(|first| first.to_uppercase().to_string());
        Self::new(
            status,
            format!("{}{}.", first.unwrap_or_default(), letters.as_str()),
        )
    }
}

#[derive(Serialize)]
pub struct FaceStatus {
    analysis: AnalysisStatus,
    counts: FaceCounts,
    /// Shown to the user.
    models: ModelNames,
}

#[derive(Serialize)]
struct ModelNames {
    finding: &'static str,
    recognising: &'static str,
}

/// Polled by the interface while an analysis is running.
pub async fn status(State(state): State<AppState>) -> ApiResult<FaceStatus> {
    blocking(move || {
        // Read first: if the analysis ends just after, the interface asks again
        // and cannot miss its last photos.
        let analysis = state.faces.status();
        let location = location(&state)?;
        let faces = FaceStore::open_existing(state.faces.faces_dir())?;
        let photos = state
            .store
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .photo_contents(location.root_name())?;
        let counts = counts(&photos, faces.as_ref())?;
        Ok(Json(FaceStatus {
            analysis,
            counts,
            models: ModelNames {
                finding: DETECTOR,
                recognising: RECOGNISER,
            },
        }))
    })
    .await
}

/// Starts looking for faces in the photos not analysed yet.
pub async fn analyse(State(state): State<AppState>) -> Result<StatusCode, ApiError> {
    blocking(move || {
        let location = location(&state)?;
        if state.faces.start(location) {
            Ok(StatusCode::ACCEPTED)
        } else {
            Err(ApiError::new(
                StatusCode::CONFLICT,
                "L'analyse des visages est déjà en cours.",
            ))
        }
    })
    .await
}

pub async fn stop(State(state): State<AppState>) -> StatusCode {
    state.faces.request_stop();
    StatusCode::ACCEPTED
}

/// Groups of the library, the largest first, then those who have a name but are
/// only in other libraries.
pub async fn list(State(state): State<AppState>) -> ApiResult<Vec<FaceGroup>> {
    blocking(move || {
        let location = location(&state)?;
        let Some(faces) = FaceStore::open_existing(state.faces.faces_dir())? else {
            return Ok(Json(Vec::new()));
        };
        let sizes = state
            .store
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .photo_sizes(location.root_name())?;
        Ok(Json(groups(&sizes, &faces)?))
    })
    .await
}

#[derive(Serialize)]
pub struct GroupPhoto {
    #[serde(flatten)]
    photo: GalleryPhoto,
    /// Where the person is: once, except with a mirror or in a collage.
    frames: Vec<Area>,
}

/// Photos of one group, most recent first. Identical copies are given once.
pub async fn one(
    State(state): State<AppState>,
    Path(number): Path<i64>,
) -> ApiResult<Vec<GroupPhoto>> {
    blocking(move || {
        let location = location(&state)?;
        let mut frames: HashMap<_, Vec<Area>> = HashMap::new();
        for face in existing(&state)?.faces_of_group(number)? {
            let frame = face.frame.into();
            frames.entry(face.photo).or_default().push(frame);
        }
        let contents: Vec<_> = frames.keys().copied().collect();
        let photos = state
            .store
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .photos_by_content(location.root_name(), &contents)?;
        let photos = photos.into_iter().map(|photo| GroupPhoto {
            frames: blake3::Hash::from_hex(&photo.hash)
                .ok()
                .and_then(|hash| frames.remove(&hash))
                .unwrap_or_default(),
            photo,
        });
        Ok(Json(photos.collect()))
    })
    .await
}

/// Who is on a photo, for the full screen.
pub async fn people_on(
    State(state): State<AppState>,
    Path(hash): Path<String>,
) -> ApiResult<Vec<Person>> {
    blocking(move || {
        let hash = blake3::Hash::from_hex(&hash)
            .map_err(|_| ApiError::new(StatusCode::NOT_FOUND, "Photo introuvable."))?;
        let faces = FaceStore::open_existing(state.faces.faces_dir())?;
        let people = faces.map(|faces| people(&hash, &faces)).transpose()?;
        Ok(Json(people.unwrap_or_default()))
    })
    .await
}

#[derive(Deserialize)]
pub struct NewName {
    /// Empty to take the name away.
    name: String,
}

pub async fn rename(
    State(state): State<AppState>,
    Path(number): Path<i64>,
    Json(new): Json<NewName>,
) -> Result<StatusCode, ApiError> {
    blocking(move || {
        let name = clean_name(&new.name)
            .map_err(|message| ApiError::new(StatusCode::BAD_REQUEST, message))?;
        existing(&state)?.rename(number, name.as_deref())?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[derive(Deserialize)]
pub struct Union {
    /// Number of the group that stays, with its name.
    into: i64,
}

/// Only on the word of the user.
pub async fn join(
    State(state): State<AppState>,
    Path(number): Path<i64>,
    Json(union): Json<Union>,
) -> Result<StatusCode, ApiError> {
    blocking(move || {
        existing(&state)?.join(number, union.into)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[derive(Deserialize)]
pub struct OtherPerson {
    /// Hashes.
    photos: Vec<String>,
    /// Who it is, if the user knows.
    name: Option<String>,
}

/// These photos do not show the person of the group.
pub async fn take_out(
    State(state): State<AppState>,
    Path(number): Path<i64>,
    Json(other): Json<OtherPerson>,
) -> Result<StatusCode, ApiError> {
    blocking(move || {
        let photos: Vec<_> = other
            .photos
            .iter()
            .filter_map(|hash| blake3::Hash::from_hex(hash).ok())
            .collect();
        let name = clean_name(other.name.as_deref().unwrap_or_default())
            .map_err(|message| ApiError::new(StatusCode::BAD_REQUEST, message))?;
        existing(&state)?.take_out(number, &photos, name.as_deref())?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// The one that can be undone, if any.
pub async fn latest_correction(State(state): State<AppState>) -> ApiResult<Option<Correction>> {
    blocking(move || {
        let faces = FaceStore::open_existing(state.faces.faces_dir())?;
        let latest = faces.map(|faces| faces.latest_correction()).transpose()?;
        Ok(Json(latest.flatten()))
    })
    .await
}

pub async fn undo(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    blocking(move || {
        existing(&state)?.undo(id)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// To name or open a group. There is none before the first analysis.
fn existing(state: &AppState) -> Result<FaceStore, ApiError> {
    Ok(FaceStore::open_existing(state.faces.faces_dir())?.ok_or(FaceStoreError::UnknownGroup)?)
}

/// A face cut out of its photo. The thumbnail would be too coarse for someone at
/// the back of a group.
///
/// The address says everything about the picture, so the browser can keep it.
pub async fn portrait(
    State(state): State<AppState>,
    Path(hash): Path<String>,
    Query(area): Query<Area>,
) -> Result<Response, ApiError> {
    blocking(move || {
        let not_found = || ApiError::new(StatusCode::NOT_FOUND, "Photo introuvable.");
        let hash = blake3::Hash::from_hex(&hash).map_err(|_| not_found())?;
        let location = location(&state)?;
        // The index is released before reading: a slow disk blocks nothing else.
        let place = state
            .store
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .place_of(location.root_name(), MediaKind::Photo, &hash)?
            .ok_or_else(not_found)?;
        let unreadable = |reason: String| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                format!("Photo inaccessible : {reason}."),
            )
        };
        let content = originals::read_expected(location.root(), &place.path, &hash)
            .map_err(|reason| unreadable(reason.to_string()))?;
        let picture = media::portrait(&content, &area.into())
            .map_err(|error| unreadable(error.to_string()))?;
        let headers = [
            (header::CONTENT_TYPE, "image/jpeg"),
            (
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable",
            ),
        ];
        Ok((headers, picture).into_response())
    })
    .await
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::tests::TestApp;
    use super::*;
    use crate::models::ModelError;
    use crate::test_support::{TestFolder, TestPhoto};

    async fn wait(app: &TestApp) -> Value {
        loop {
            let status = app.json("/api/faces").await;
            if status["analysis"]["state"] != "running" && status["analysis"]["state"] != "grouping"
            {
                return status;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    }

    async fn start(app: &TestApp) -> StatusCode {
        let response = app.send("POST", "/api/faces/analysis", None).await;
        response.status()
    }

    #[tokio::test]
    async fn an_analysis_is_asked_for_then_followed() {
        let app = TestApp::new();
        assert_eq!(start(&app).await, StatusCode::CONFLICT);
        let library = &app.fixture.library;
        library.write("one.jpg", &TestPhoto::new(100, 40).jpeg());
        library.write("two.jpg", &TestPhoto::new(200, 40).jpeg());
        app.choose(&app.fixture.root).await;
        app.wait_for_scan().await;

        let status = app.json("/api/faces").await;
        let counts = json!({
            "analysed": 0, "remaining": 2, "faces": 0, "groups": 0, "alone": 0, "waiting": 0,
        });
        assert_eq!(
            status,
            json!({
                "analysis": { "state": "idle" },
                "counts": counts,
                "models": { "finding": "YuNet", "recognising": "AuraFace" },
            })
        );

        assert_eq!(start(&app).await, StatusCode::ACCEPTED);
        let status = wait(&app).await;
        let report = json!({ "analysed": 2, "faces": 3, "skipped": [], "stopped": false });
        assert_eq!(
            status["analysis"],
            json!({ "state": "done", "report": report })
        );
        // The menu learns it without asking for the counts.
        assert_eq!(app.json("/api/status").await["faces"], status["analysis"]);
        let counts = json!({
            "analysed": 2, "remaining": 0, "faces": 3, "groups": 1, "alone": 1, "waiting": 0,
        });
        assert_eq!(status["counts"], counts);

        // The report does not follow to another library, but what is known of a
        // photo does.
        let other = TestFolder::new();
        other.write("same.jpg", &TestPhoto::new(100, 40).jpeg());
        other.write("other.jpg", &TestPhoto::new(101, 40).jpeg());
        app.choose(other.path()).await;
        app.wait_for_scan().await;
        let status = app.json("/api/faces").await;
        assert_eq!(status["analysis"]["state"], "idle");
        assert_eq!(status["counts"]["remaining"], 1);
        assert_eq!(status["counts"]["faces"], 1);
    }

    #[tokio::test]
    async fn without_the_models_nothing_is_written() {
        let app = TestApp::with_finder(|| Err(ModelError::Unexpected("model.onnx")));
        app.fixture
            .library
            .write("a.jpg", &TestPhoto::new(100, 40).jpeg());
        app.choose(&app.fixture.root).await;
        app.wait_for_scan().await;
        let before = app.fixture.library.snapshot();

        assert_eq!(start(&app).await, StatusCode::ACCEPTED);
        let status = wait(&app).await;
        assert_eq!(status["analysis"]["state"], "failed");
        let message = status["analysis"]["message"].as_str().unwrap();
        assert!(message.contains("model.onnx"), "{message}");
        assert_eq!(app.fixture.library.snapshot(), before);
        assert!(!app.fixture.data.path().join("visages").exists());
    }

    #[tokio::test]
    async fn a_missing_model_is_named() {
        let app = TestApp::with_finder(|| {
            Err(ModelError::Missing {
                name: "model.onnx",
                folder: "models".into(),
            })
        });
        app.choose(&app.fixture.root).await;
        app.wait_for_scan().await;
        assert_eq!(start(&app).await, StatusCode::ACCEPTED);
        let expected = json!({
            "state": "missing_model", "file": "model.onnx", "folder": "models",
        });
        assert_eq!(wait(&app).await["analysis"], expected);
    }

    /// Two photos of one face each, the same person, and one of two faces: that
    /// person and someone else, group 2.
    async fn analysed() -> TestApp {
        let app = TestApp::new();
        let library = &app.fixture.library;
        for (path, width, date) in [
            ("a.jpg", 100, "2019:07:14 10:30:00"),
            ("b.jpg", 101, "2021:07:14 10:30:00"),
            ("two.jpg", 200, "2020:07:14 10:30:00"),
        ] {
            let photo = TestPhoto::new(width, 40).taken(date).jpeg();
            library.write(path, &photo);
        }
        app.choose(&app.fixture.root).await;
        app.wait_for_scan().await;
        assert_eq!(app.json("/api/faces/groups").await, json!([]));
        start(&app).await;
        wait(&app).await;
        app
    }

    async fn change(app: &TestApp, method: &str, path: &str, body: Value) -> StatusCode {
        app.send(method, path, Some(body)).await.status()
    }

    /// Number, name and photos of each group.
    async fn summary(app: &TestApp) -> Value {
        let groups = app.json("/api/faces/groups").await;
        let groups = groups.as_array().unwrap().iter();
        groups
            .map(|group| json!([group["number"], group["name"], group["photos"]]))
            .collect()
    }

    #[tokio::test]
    async fn groups_are_listed_opened_named_and_joined() {
        let app = analysed().await;
        assert_eq!(summary(&app).await, json!([[1, null, 3], [2, null, 1]]));

        let photos = app.json("/api/faces/groups/1").await;
        let paths: Vec<_> = photos
            .as_array()
            .unwrap()
            .iter()
            .map(|p| &p["path"])
            .collect();
        assert_eq!(paths, ["b.jpg", "two.jpg", "a.jpg"]);
        assert_eq!(photos[0]["frames"][0]["top"], 0.25);

        let name = |name: &str| json!({ "name": name });
        let path = "/api/faces/groups/1/name";
        assert_eq!(change(&app, "PUT", path, name(" Léa ")).await, 204);
        let other = "/api/faces/groups/2/name";
        assert_eq!(change(&app, "PUT", other, name("LÉA")).await, 409);
        assert_eq!(
            change(&app, "PUT", other, name(&"a".repeat(101))).await,
            400
        );
        assert_eq!(change(&app, "PUT", other, name("Paul")).await, 204);
        assert_eq!(change(&app, "PUT", other, name("")).await, 204);
        assert_eq!(summary(&app).await, json!([[1, "Léa", 3], [2, null, 1]]));

        let join = "/api/faces/groups/2/join";
        assert_eq!(change(&app, "POST", join, json!({ "into": 1 })).await, 204);
        assert_eq!(summary(&app).await, json!([[1, "Léa", 3]]));
        assert_eq!(change(&app, "PUT", other, name("Paul")).await, 404);
        // Twice on the photo of the union.
        let photos = app.json("/api/faces/groups/1").await;
        assert_eq!(photos[1]["frames"].as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_photo_says_who_is_on_it() {
        let app = analysed().await;
        let path = |hash: &Value| format!("/api/faces/photos/{}", hash.as_str().unwrap());
        let photos = app.json("/api/faces/groups/1").await;
        let name = json!({ "name": "Léa" });
        change(&app, "PUT", "/api/faces/groups/2/name", name).await;

        let both = app.json(&path(&photos[1]["hash"])).await;
        let mut who: Vec<_> = both
            .as_array()
            .unwrap()
            .iter()
            .map(|person| (person["number"].as_i64(), person["name"].as_str()))
            .collect();
        who.sort_unstable();
        assert_eq!(who, [(Some(1), None), (Some(2), Some("Léa"))]);

        // Twice in the photo, as in a mirror: one person.
        change(
            &app,
            "POST",
            "/api/faces/groups/1/join",
            json!({ "into": 2 }),
        )
        .await;
        let one = app.json(&path(&photos[1]["hash"])).await;
        assert_eq!(one.as_array().unwrap().len(), 1);
        assert_eq!(one[0]["frames"].as_array().unwrap().len(), 2);

        // Not analysed.
        let unknown = json!(blake3::hash(b"unknown").to_hex().to_string());
        assert_eq!(app.json(&path(&unknown)).await, json!([]));
        assert_eq!(
            app.send("GET", "/api/faces/photos/x", None).await.status(),
            404
        );
    }

    #[tokio::test]
    async fn photos_are_taken_out_of_a_group_and_put_back() {
        let app = analysed().await;
        let photos = app.json("/api/faces/groups/1").await;
        let hashes = json!([photos[0]["hash"], photos[2]["hash"]]);
        let remove = "/api/faces/groups/1/remove";
        let latest = "/api/faces/corrections/latest";
        assert_eq!(app.json(latest).await, Value::Null);

        let body = json!({ "photos": [photos[1]["hash"]], "name": null });
        assert_eq!(change(&app, "POST", remove, body).await, 204);
        assert_eq!(summary(&app).await[0], json!([1, null, 2]));
        let body = json!({ "photos": hashes, "name": " Léa " });
        assert_eq!(change(&app, "POST", remove, body.clone()).await, 204);
        assert_eq!(summary(&app).await[0][1], "Léa");
        // A second click: the group is empty.
        assert_eq!(change(&app, "POST", remove, body).await, 404);

        for (action, expected) in [
            ("give", json!([1, null, 2])),
            ("remove", json!([1, null, 3])),
        ] {
            let correction = app.json(latest).await;
            assert_eq!(correction["action"], action);
            let undo = format!("/api/faces/corrections/{}/undo", correction["id"]);
            assert_eq!(change(&app, "POST", &undo, Value::Null).await, 204);
            assert_eq!(summary(&app).await[0], expected);
            assert_eq!(change(&app, "POST", &undo, Value::Null).await, 409);
        }
        assert_eq!(app.json(latest).await, Value::Null);

        // Undone, but not forgotten.
        let history = app.json("/api/history").await;
        assert_eq!(history.as_array().unwrap().len(), 2);
        assert_eq!(history[0]["kind"], "correction");
        assert_eq!(history[0]["after"], "Léa");
        assert!(history[1]["made_at"].is_string() && history[1]["undone_at"].is_string());
        let next = format!("/api/history?before_correction={}", history[0]["id"]);
        assert_eq!(app.json(&next).await, json!([history[1]]));
    }

    #[tokio::test]
    async fn faces_and_names_are_shared_by_a_folder_and_the_one_around_it() {
        let app = TestApp::new();
        let library = &app.fixture.library;
        let photo = |width| TestPhoto::new(width, 40).jpeg();
        library.write("two.jpg", &photo(200));
        library.write("Matthieu/a.jpg", &photo(100));
        library.write("Matthieu/b.jpg", &photo(101));
        app.choose(library.path()).await;
        app.wait_for_scan().await;
        let before = library.snapshot();
        start(&app).await;
        wait(&app).await;
        // Nothing is written among the photos.
        assert_eq!(library.snapshot(), before);
        let groups = summary(&app).await;
        let name = json!({ "name": "Léa" });
        for (group, name) in [(0, name), (1, json!({ "name": "Paul" }))] {
            let path = format!("/api/faces/groups/{}/name", groups[group][0]);
            assert_eq!(change(&app, "PUT", &path, name).await, 204);
        }

        app.choose(&library.path().join("Matthieu")).await;
        app.wait_for_scan().await;
        let status = app.json("/api/faces").await;
        assert_eq!(status["counts"]["remaining"], 0);
        // Paul is not in this folder, but his name is taken.
        let numbers = [&groups[0][0], &groups[1][0]];
        let expected = json!([[numbers[0], "Léa", 2], [numbers[1], "Paul", 0]]);
        assert_eq!(summary(&app).await, expected);
    }

    #[tokio::test]
    async fn without_any_analysis_there_is_no_group_and_nothing_is_written() {
        let app = TestApp::new();
        app.choose(&app.fixture.root).await;
        app.wait_for_scan().await;
        let before = app.fixture.library.snapshot();
        let path = "/api/faces/groups/1/name";
        assert_eq!(
            change(&app, "PUT", path, json!({ "name": "Léa" })).await,
            404
        );
        assert_eq!(app.json("/api/faces/groups").await, json!([]));
        assert_eq!(app.fixture.library.snapshot(), before);
    }

    #[tokio::test]
    async fn a_portrait_is_a_small_square_picture() {
        let app = analysed().await;
        let group = &app.json("/api/faces/groups").await[0];
        let portrait = &group["portrait"];
        let hash = portrait["photo"].as_str().unwrap();
        let address = |hash: &str, frame: &Value| {
            let share = |name: &str| frame[name].as_f64().unwrap();
            format!(
                "/api/faces/portraits/{hash}?left={}&top={}&width={}&height={}",
                share("left"),
                share("top"),
                share("width"),
                share("height"),
            )
        };
        let response = app
            .send("GET", &address(hash, &portrait["frame"]), None)
            .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX).await;
        let picture = image::load_from_memory(&body.unwrap()).unwrap();
        assert_eq!(picture.width(), picture.height());

        let unknown = address(&"0".repeat(64), &portrait["frame"]);
        assert_eq!(app.send("GET", &unknown, None).await.status(), 404);
        app.fixture.library.write("a.jpg", b"changed");
        app.fixture.library.write("b.jpg", b"changed");
        app.fixture.library.write("two.jpg", b"changed");
        let gone = app
            .send("GET", &address(hash, &portrait["frame"]), None)
            .await;
        assert_eq!(gone.status(), StatusCode::NOT_FOUND);
    }
}
