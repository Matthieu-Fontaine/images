//! Requests about the faces found in photos.

use std::sync::PoisonError;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Serialize;

use super::{ApiError, ApiResult, blocking, location};
use crate::faces::{AnalysisStatus, FaceCounts, FaceStore, FaceStoreError, counts};
use crate::web::AppState;

impl From<FaceStoreError> for ApiError {
    fn from(error: FaceStoreError) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, format!("{error}."))
    }
}

#[derive(Serialize)]
pub struct FaceStatus {
    analysis: AnalysisStatus,
    counts: FaceCounts,
}

/// Polled by the interface while an analysis is running.
pub async fn status(State(state): State<AppState>) -> ApiResult<FaceStatus> {
    blocking(move || {
        // Read first: if the analysis ends just after, the interface asks again
        // and cannot miss its last photos.
        let analysis = state.faces.status();
        let location = location(&state)?;
        let faces = FaceStore::open_existing(location.root())?;
        let photos = state
            .store
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .photo_contents(location.root_name())?;
        let counts = counts(&photos, faces.as_ref())?;
        Ok(Json(FaceStatus { analysis, counts }))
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
        let counts = json!({ "analysed": 0, "remaining": 2, "faces": 0, "groups": 0, "alone": 0 });
        assert_eq!(
            status,
            json!({ "analysis": { "state": "idle" }, "counts": counts })
        );

        assert_eq!(start(&app).await, StatusCode::ACCEPTED);
        let status = wait(&app).await;
        let report = json!({ "analysed": 2, "faces": 3, "skipped": [], "stopped": false });
        assert_eq!(
            status["analysis"],
            json!({ "state": "done", "report": report })
        );
        let counts = json!({ "analysed": 2, "remaining": 0, "faces": 3, "groups": 1, "alone": 1 });
        assert_eq!(status["counts"], counts);

        // The result does not follow to another library.
        let other = TestFolder::new();
        other.write("other.jpg", &TestPhoto::new(100, 40).jpeg());
        app.choose(other.path()).await;
        app.wait_for_scan().await;
        let status = app.json("/api/faces").await;
        assert_eq!(status["analysis"]["state"], "idle");
        assert_eq!(status["counts"]["remaining"], 1);
    }

    #[tokio::test]
    async fn without_the_models_nothing_is_written_in_the_library() {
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
    }
}
