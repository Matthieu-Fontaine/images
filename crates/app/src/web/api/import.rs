//! Requests that prepare an import, then make it.

use std::path::PathBuf;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

use super::{ApiError, blocking, location};
use crate::import::{Chosen, ImportStatus, NotStarted, SourceError, Sources};
use crate::phone::{self, PhoneError, Plugged};
use crate::web::AppState;

impl From<SourceError> for ApiError {
    fn from(error: SourceError) -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            format!("Importation refusée : {error}."),
        )
    }
}

impl From<PhoneError> for ApiError {
    fn from(error: PhoneError) -> Self {
        Self::new(
            StatusCode::CONFLICT,
            format!("Importation refusée : {error}."),
        )
    }
}

/// Polled by the interface while an analysis or a copy is running.
pub async fn status(State(state): State<AppState>) -> Json<ImportStatus> {
    Json(state.importer.status())
}

#[derive(Deserialize)]
pub struct ChosenSources {
    sources: Vec<PathBuf>,
}

/// Starts looking for what is new in these folders. No file is changed.
pub async fn analyse(
    State(state): State<AppState>,
    Json(chosen): Json<ChosenSources>,
) -> Result<StatusCode, ApiError> {
    blocking(move || {
        let location = location(&state)?;
        let sources = Sources::new(&location, &chosen.sources)?;
        if state
            .importer
            .start_analysis(location, Chosen::Folders(sources))
        {
            Ok(StatusCode::ACCEPTED)
        } else {
            Err(ApiError::busy())
        }
    })
    .await
}

#[derive(Serialize)]
pub struct PluggedPhone {
    id: String,
    name: String,
}

/// Phones plugged into the computer that runs the application. Asks them
/// nothing.
pub async fn phones() -> Result<Json<Vec<PluggedPhone>>, ApiError> {
    blocking(|| {
        let phones = phone::plugged()?.into_iter().map(|phone| PluggedPhone {
            id: phone.id(),
            name: phone.name(),
        });
        Ok(Json(phones.collect()))
    })
    .await
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PhoneCard {
    Ready {
        name: String,
        bytes_used: u64,
        bytes_total: u64,
    },
    /// Usually locked. Not an error: the page asks again until it is ready.
    Waiting { reason: String },
}

/// Introduces a phone before it is read: model and space used.
pub async fn introduce_phone(Path(id): Path<String>) -> Result<Json<PhoneCard>, ApiError> {
    blocking(move || {
        let card = find_phone(&id).and_then(|phone| phone::introduce(&phone));
        Ok(Json(match card {
            Ok(card) => PhoneCard::Ready {
                name: card.name,
                bytes_used: card.bytes_used,
                bytes_total: card.bytes_total,
            },
            Err(error) => PhoneCard::Waiting {
                reason: error.to_string(),
            },
        }))
    })
    .await
}

fn find_phone(id: &str) -> Result<Plugged, PhoneError> {
    let mut phones = phone::plugged()?.into_iter();
    phones
        .find(|phone| phone.id() == id)
        .ok_or(PhoneError::NotFound)
}

#[derive(Deserialize)]
pub struct ChosenPhone {
    phone: String,
}

/// Same as [`analyse`], for everything a phone contains.
pub async fn analyse_phone(
    State(state): State<AppState>,
    Json(chosen): Json<ChosenPhone>,
) -> Result<StatusCode, ApiError> {
    blocking(move || {
        let location = location(&state)?;
        let phone = find_phone(&chosen.phone)?;
        if state
            .importer
            .start_analysis(location, Chosen::Phone(phone))
        {
            Ok(StatusCode::ACCEPTED)
        } else {
            Err(ApiError::busy())
        }
    })
    .await
}

/// Copies what the latest analysis found new. The user has seen its summary, and
/// confirms it.
pub async fn copy(State(state): State<AppState>) -> Result<StatusCode, ApiError> {
    match state.importer.start_copy() {
        Ok(()) => Ok(StatusCode::ACCEPTED),
        Err(NotStarted::Busy) => Err(ApiError::busy()),
        Err(NotStarted::NothingToCopy) => Err(ApiError::new(
            StatusCode::CONFLICT,
            "Il n'y a rien à importer. Relancez l'analyse.",
        )),
    }
}

pub async fn stop(State(state): State<AppState>) -> StatusCode {
    state.importer.request_stop();
    StatusCode::ACCEPTED
}

/// Closes the latest result. No file is concerned.
pub async fn forget(State(state): State<AppState>) -> StatusCode {
    state.importer.forget();
    StatusCode::NO_CONTENT
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::tests::TestApp;
    use super::*;
    use crate::test_support::{TestFolder, TestPhoto};

    /// Waits for the end of an analysis or of a copy.
    async fn wait(app: &TestApp) -> Value {
        loop {
            let status = app.json("/api/import").await;
            if status["state"] != "analysing" && status["state"] != "copying" {
                return status;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    }

    #[tokio::test]
    async fn the_page_learns_what_is_new_before_deciding() {
        let app = TestApp::new();
        let known = TestPhoto::new(60, 40).jpeg();
        app.fixture.library.write("a.jpg", &known);
        let usb = TestFolder::new();
        usb.write("known.jpg", &known);
        usb.write("new.jpg", &TestPhoto::new(90, 40).jpeg());
        usb.write("a.gif", b"gif");
        usb.write("empty.jpg", b"");
        let request = json!({ "sources": [usb.path()] });
        let start = || app.send("POST", "/api/import/analysis", Some(request.clone()));

        // No library yet.
        assert_eq!(start().await.status(), StatusCode::CONFLICT);
        app.choose(&app.fixture.root).await;
        app.wait_for_scan().await;
        assert_eq!(app.json("/api/import").await, json!({ "state": "idle" }));

        assert_eq!(start().await.status(), StatusCode::ACCEPTED);
        let status = wait(&app).await;
        assert_eq!(status["state"], "ready", "{status}");
        let photos = json!({ "new": 1, "present": 1, "repeated": 0 });
        assert_eq!(status["summary"]["photos"], photos);
        assert_eq!(status["sources"].as_array().unwrap().len(), 1);

        // Closed without copying: there is nothing left to confirm.
        let closed = app.send("DELETE", "/api/import", None).await;
        assert_eq!(closed.status(), StatusCode::NO_CONTENT);
        let refused = app.send("POST", "/api/import/copy", None).await;
        assert_eq!(refused.status(), StatusCode::CONFLICT);
        assert_eq!(start().await.status(), StatusCode::ACCEPTED);
        assert_eq!(wait(&app).await["state"], "ready");

        // Confirmed: copied, then scanned without asking. It serves only once.
        let copy = || app.send("POST", "/api/import/copy", None);
        assert_eq!(copy().await.status(), StatusCode::ACCEPTED);
        let status = wait(&app).await;
        assert_eq!(status["state"], "done", "{status}");
        assert_eq!(status["report"]["photos"], 1);
        // Still on the source only: said again, before the user erases it.
        assert_eq!(status["ignored"][0]["extension"], "gif");
        assert_eq!(status["problems"].as_array().unwrap().len(), 1);
        app.wait_for_scan().await;
        let library = app.json("/api/status").await;
        assert_eq!(library["library"]["photos"]["ready"], 2);
        assert_eq!(copy().await.status(), StatusCode::CONFLICT);

        // Only the copy is in the history: the analysis changed nothing.
        let history = app.json("/api/history").await;
        assert_eq!(history.as_array().unwrap().len(), 1);
        assert_eq!(
            (&history[0]["kind"], &history[0]["copied"]),
            (&json!("import"), &json!(1))
        );
        let files = app.json("/api/history/imports/1").await;
        assert!(files[0]["source"].as_str().unwrap().ends_with("new.jpg"));
        assert_eq!(files[0]["state"], "copied");

        // The library is free again, and choosing it forgets the result.
        assert_eq!(app.choose(&app.fixture.root).await, StatusCode::ACCEPTED);
        app.wait_for_scan().await;
        assert_eq!(app.json("/api/import").await, json!({ "state": "idle" }));
    }

    /// The whole import of a phone, twice. The phone is virtual: a real one that
    /// happens to be plugged in is only listed, and only on Windows: the Linux
    /// that runs the tests may have no USB port.
    #[tokio::test]
    async fn a_phone_is_imported_and_the_second_time_nothing_is_new() {
        use mtp_rs::virtual_device::{
            VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device,
            unregister_virtual_device,
        };

        let app = TestApp::new();
        let known = TestPhoto::new(60, 40).jpeg();
        app.fixture.library.write("a.jpg", &known);
        app.choose(&app.fixture.root).await;
        app.wait_for_scan().await;

        let folder = TestFolder::new();
        folder.write("DCIM/Camera/known.jpg", &known);
        folder.write("DCIM/Camera/new.jpg", &TestPhoto::new(90, 40).jpeg());
        folder.write("Pictures/other.jpg", &TestPhoto::new(40, 90).jpeg());
        folder.write("Pictures/.thumbnails/1.jpg", b"small");
        folder.set_modified("DCIM/Camera/new.jpg", 1_700_000_000);
        let before = folder.snapshot();
        let virtual_phone = register_virtual_device(&VirtualDeviceConfig {
            manufacturer: "samsung".to_owned(),
            model: "SM-API".to_owned(),
            serial: "api-test".to_owned(),
            storages: vec![VirtualStorageConfig {
                description: "Internal storage".to_owned(),
                capacity: 1 << 40,
                backing_dir: folder.path().to_owned(),
                read_only: true,
            }],
            watch_backing_dirs: false,
            dates_include_offset: true,
            ..Default::default()
        });

        let analyse = || {
            let phone = Chosen::Phone(virtual_phone.clone().into());
            let location = app.fixture.location();
            assert!(app.importer.start_analysis(location, phone));
        };
        let request = |phone: &str| {
            let request = json!({ "phone": phone });
            app.send("POST", "/api/import/phones/analysis", Some(request))
        };
        let card = app.json("/api/import/phones/unknown").await;
        assert_eq!(card["state"], "waiting");
        let refused = request("never plugged").await;
        assert_eq!(refused.status(), StatusCode::CONFLICT);

        // Closed without copying: the phone is let go, and can be opened again.
        if cfg!(windows) {
            let phones = app.json("/api/import/phones").await;
            let mut phones = phones.as_array().unwrap().iter();
            assert!(phones.any(|phone| phone["id"] == "api-test"));
            let card = app.json("/api/import/phones/api-test").await;
            assert_eq!(
                (&card["state"], &card["name"]),
                (&json!("ready"), &json!("Samsung SM-API"))
            );
            assert_eq!(request("api-test").await.status(), StatusCode::ACCEPTED);
        } else {
            analyse();
        }
        assert_eq!(wait(&app).await["state"], "ready");
        let closed = app.send("DELETE", "/api/import", None).await;
        assert_eq!(closed.status(), StatusCode::NO_CONTENT);

        analyse();
        let status = wait(&app).await;
        assert_eq!(status["sources"], json!(["Samsung SM-API"]), "{status}");
        let summary = &status["summary"];
        let photos = json!({ "new": 2, "present": 1, "repeated": 0 });
        assert_eq!(summary["photos"], photos);
        assert_eq!(summary["thumbnail_folders"], 1);
        assert_eq!(
            summary["folders"][0]["folder"],
            "Samsung SM-API : DCIM/Camera"
        );

        let copied = app.send("POST", "/api/import/copy", None).await;
        assert_eq!(copied.status(), StatusCode::ACCEPTED);
        let status = wait(&app).await;
        assert_eq!(status["state"], "done", "{status}");
        assert_eq!(status["report"]["photos"], 2);
        app.wait_for_scan().await;
        let place = status["report"]["folder"].as_str().unwrap();
        let place = app.fixture.root.join(place).join("Samsung SM-API");
        let copy = place.join("DCIM/Camera/new.jpg");
        let original = folder.path().join("DCIM/Camera/new.jpg");
        assert_eq!(
            std::fs::read(&copy).unwrap(),
            std::fs::read(&original).unwrap()
        );
        let date = |path: &std::path::Path| path.metadata().unwrap().modified().unwrap();
        assert_eq!(date(&copy), date(&original));
        assert!(place.join("Pictures/other.jpg").exists());
        assert!(!place.join("Pictures/.thumbnails").exists());

        analyse();
        let status = wait(&app).await;
        let photos = json!({ "new": 0, "present": 3, "repeated": 0 });
        assert_eq!(status["summary"]["photos"], photos, "{status}");
        assert_eq!(folder.snapshot(), before);

        unregister_virtual_device(virtual_phone.location_id);
        assert_eq!(request("api-test").await.status(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn the_library_itself_and_a_busy_library_are_refused() {
        let app = TestApp::new();
        app.choose(&app.fixture.root).await;
        app.wait_for_scan().await;
        let start = |folder: PathBuf| {
            let request = json!({ "sources": [folder] });
            app.send("POST", "/api/import/analysis", Some(request))
        };
        let refused = start(app.fixture.root.clone()).await;
        assert_eq!(refused.status(), StatusCode::BAD_REQUEST);

        let usb = TestFolder::new();
        let reservation = app.scanner.reserve().unwrap();
        let refused = start(usb.path().to_owned()).await;
        assert_eq!(refused.status(), StatusCode::CONFLICT);
        assert_eq!(app.json("/api/import").await["state"], "idle");
        drop(reservation);
    }
}
