//! Sends videos to the player of the browser, one piece at a time.
//!
//! A video can weigh more than the memory. The browser asks for a range of bytes
//! and accepts to receive less than it asked for: it then asks for what follows.
//! Jumping to another moment of the video is a request for another range.

use std::path::Path;
use std::sync::PoisonError;

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use photo_core::byte_range::ByteRange;
use photo_core::media_kind::MediaKind;

use super::{ApiError, blocking};
use crate::originals::{self, IssueReason};
use crate::web::AppState;

/// Most of what one answer holds in memory: a few seconds of a video.
const MAX_PIECE_BYTES: u64 = 4 * 1024 * 1024;

pub async fn video(
    State(state): State<AppState>,
    UrlPath(hash): UrlPath<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    blocking(move || {
        let not_found = || ApiError::new(StatusCode::NOT_FOUND, "Vidéo introuvable.");
        let hash = blake3::Hash::from_hex(&hash).map_err(|_| not_found())?;
        let (root, place) = {
            // Released before reading, so that a slow disk blocks nothing else.
            let store = state.store.lock().unwrap_or_else(PoisonError::into_inner);
            let root = store.selected_library()?.ok_or_else(ApiError::no_library)?;
            let place = store
                .place_of(&root, MediaKind::Video, &hash)?
                .ok_or_else(not_found)?;
            (root, place)
        };

        let size = place.stamp.size;
        let asked = headers
            .get(header::RANGE)
            .and_then(|range| range.to_str().ok());
        let Some(range) = asked.and_then(|range| ByteRange::parse(range, size)) else {
            // Without a range, the answer would have to be the whole video.
            let refusal = ApiError::new(
                StatusCode::RANGE_NOT_SATISFIABLE,
                "Une vidéo se demande par morceaux.",
            );
            let size = [(header::CONTENT_RANGE, format!("bytes */{size}"))];
            return Ok((size, refusal).into_response());
        };
        let range = range.at_most(MAX_PIECE_BYTES);
        // At most MAX_PIECE_BYTES, so it always fits.
        let length = usize::try_from(range.length()).unwrap_or(0);
        let content = originals::read_range(
            Path::new(&root),
            &place.path,
            place.stamp,
            range.first,
            length,
        )
        .map_err(|reason| {
            let status = match reason {
                IssueReason::ChangedSinceScan => StatusCode::CONFLICT,
                _ => StatusCode::NOT_FOUND,
            };
            ApiError::new(status, format!("Vidéo inaccessible : {reason}."))
        })?;

        let headers = [
            (
                header::CONTENT_TYPE,
                content_type(place.path.file_name()).to_owned(),
            ),
            (header::ACCEPT_RANGES, "bytes".to_owned()),
            (
                header::CONTENT_RANGE,
                format!("bytes {}-{}/{size}", range.first, range.last),
            ),
            // Lets the browser check that all the pieces are of the same video.
            (header::ETAG, format!("\"{}\"", hash.to_hex())),
            // Already on the disk: a second copy of it would be a waste.
            (header::CACHE_CONTROL, "no-store".to_owned()),
        ];
        Ok((StatusCode::PARTIAL_CONTENT, headers, content).into_response())
    })
    .await
}

/// What the browser needs to choose a decoder.
fn content_type(file_name: &str) -> &'static str {
    let extension = file_name.rsplit_once('.').map_or("", |(_, end)| end);
    match extension.to_ascii_lowercase().as_str() {
        // MOV and MP4 are nearly the same format. Browsers refuse the official
        // name of the first, "video/quicktime", even when they can play the file.
        "mp4" | "m4v" | "mov" => "video/mp4",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mpg" | "mpeg" => "video/mpeg",
        "wmv" => "video/x-ms-wmv",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;

    use super::*;
    use crate::web::api::tests::TestApp;

    /// Larger than one piece; each byte depends on its place.
    fn content() -> Vec<u8> {
        (0..MAX_PIECE_BYTES + 1000)
            .map(|index| (index / 251) as u8 ^ index as u8)
            .collect()
    }

    async fn ask(app: &TestApp, address: &str, range: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
        let response = app
            .send_with("GET", address, &[("range", range)], None)
            .await;
        let (parts, body) = response.into_parts();
        let body = to_bytes(body, usize::MAX).await.unwrap();
        (parts.status, parts.headers, body.to_vec())
    }

    #[tokio::test]
    async fn a_video_is_sent_piece_by_piece() {
        let app = TestApp::new();
        let video = content();
        app.fixture.library.write("Été/film.MOV", &video);
        app.choose(&app.fixture.root).await;
        app.wait_for_scan().await;
        let before = app.fixture.library.snapshot();
        let address = format!("/api/videos/{}", blake3::hash(&video).to_hex());

        // The browser asks for everything, and gets the first piece.
        let (status, headers, first) = ask(&app, &address, "bytes=0-").await;
        assert_eq!(status, StatusCode::PARTIAL_CONTENT);
        assert_eq!(headers[header::CONTENT_TYPE], "video/mp4");
        assert_eq!(
            headers[header::CONTENT_RANGE],
            format!("bytes 0-{}/{}", MAX_PIECE_BYTES - 1, video.len())
        );
        let (_, _, rest) = ask(&app, &address, &format!("bytes={}-", first.len())).await;
        assert!([first, rest].concat() == video);

        let (_, _, middle) = ask(&app, &address, "bytes=1000-1009").await;
        assert_eq!(middle, video[1000..1010]);

        let beyond = format!("bytes={}-", video.len());
        for refused in [beyond.as_str(), "nonsense"] {
            let (status, headers, _) = ask(&app, &address, refused).await;
            assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE, "{refused}");
            let size = format!("bytes */{}", video.len());
            assert_eq!(headers[header::CONTENT_RANGE], size);
        }
        assert_eq!(app.fixture.library.snapshot(), before);
    }

    #[tokio::test]
    async fn only_a_known_and_unchanged_video_is_sent() {
        let app = TestApp::new();
        app.fixture.library.write("film.mp4", b"video");
        app.fixture.library.write("a.jpg", b"not a video");
        app.choose(&app.fixture.root).await;
        app.wait_for_scan().await;

        for other in ["abc", blake3::hash(b"not a video").to_hex().as_str()] {
            let (status, ..) = ask(&app, &format!("/api/videos/{other}"), "bytes=0-").await;
            assert_eq!(status, StatusCode::NOT_FOUND);
        }

        let address = format!("/api/videos/{}", blake3::hash(b"video").to_hex());
        app.fixture.library.write("film.mp4", b"edited");
        let (status, ..) = ask(&app, &address, "bytes=0-").await;
        assert_eq!(status, StatusCode::CONFLICT);

        app.fixture.library.rename("film.mp4", "film.away");
        let (status, ..) = ask(&app, &address, "bytes=0-").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}
