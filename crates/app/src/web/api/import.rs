//! Requests that prepare an import.

use std::path::PathBuf;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Deserialize;

use super::{ApiError, blocking, location};
use crate::import::{ImportStatus, SourceError, Sources};
use crate::web::AppState;

impl From<SourceError> for ApiError {
    fn from(error: SourceError) -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            format!("Importation refusée : {error}."),
        )
    }
}

/// Polled by the interface while an analysis is running.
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
        if state.importer.start_analysis(location, sources) {
            Ok(StatusCode::ACCEPTED)
        } else {
            Err(ApiError::busy())
        }
    })
    .await
}

pub async fn stop(State(state): State<AppState>) -> StatusCode {
    state.importer.request_stop();
    StatusCode::ACCEPTED
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::tests::TestApp;
    use super::*;
    use crate::test_support::{TestFolder, TestPhoto};

    async fn wait_for_analysis(app: &TestApp) -> Value {
        loop {
            let status = app.json("/api/import").await;
            if status["state"] != "analysing" {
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
        let request = json!({ "sources": [usb.path()] });
        let start = || app.send("POST", "/api/import/analysis", Some(request.clone()));

        // No library yet.
        assert_eq!(start().await.status(), StatusCode::CONFLICT);
        app.choose(&app.fixture.root).await;
        app.wait_for_scan().await;
        assert_eq!(app.json("/api/import").await, json!({ "state": "idle" }));

        assert_eq!(start().await.status(), StatusCode::ACCEPTED);
        let status = wait_for_analysis(&app).await;
        assert_eq!(status["state"], "ready", "{status}");
        let photos = json!({ "new": 1, "present": 1, "repeated": 0 });
        assert_eq!(status["summary"]["photos"], photos);

        // The library is free again, and choosing it forgets the result.
        assert_eq!(app.choose(&app.fixture.root).await, StatusCode::ACCEPTED);
        app.wait_for_scan().await;
        assert_eq!(app.json("/api/import").await, json!({ "state": "idle" }));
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
