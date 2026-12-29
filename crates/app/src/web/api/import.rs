//! Requests that prepare an import, then make it.

use std::path::PathBuf;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Deserialize;

use super::{ApiError, blocking, location};
use crate::import::{ImportStatus, NotStarted, SourceError, Sources};
use crate::web::AppState;

impl From<SourceError> for ApiError {
    fn from(error: SourceError) -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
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
        if state.importer.start_analysis(location, sources) {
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
