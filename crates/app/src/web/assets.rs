//! Serves the web interface embedded in the executable.

use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

/// Files produced by `npm run build`. Release builds embed them; debug builds
/// read them from disk. `allow_missing` lets the Rust code compile and be tested
/// before the interface has been built.
#[derive(RustEmbed)]
#[folder = "../../web/dist"]
#[allow_missing = true]
struct WebAssets;

pub async fn serve(uri: Uri) -> Response {
    let path = match uri.path().trim_start_matches('/') {
        "" => "index.html",
        path => path,
    };

    match WebAssets::get(path) {
        Some(file) => (
            [(header::CONTENT_TYPE, file.metadata.mimetype())],
            file.data,
        )
            .into_response(),
        None if path == "index.html" => (
            StatusCode::SERVICE_UNAVAILABLE,
            "Interface non construite : lancez « npm run build » dans le dossier web.",
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "Page introuvable.").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn get(path: &str) -> Response {
        serve(path.parse().unwrap()).await
    }

    #[tokio::test]
    async fn files_outside_the_interface_are_not_served() {
        for path in [
            "/missing.js",
            "/../package.json",
            "/..%2Fpackage.json",
            "/C:/Windows/win.ini",
        ] {
            assert_eq!(get(path).await.status(), StatusCode::NOT_FOUND, "{path}");
        }
    }

    /// Skips the page itself when `web/dist` is absent, so that Rust tests do not
    /// need Node. It looks at the real folder: asking `WebAssets` would hide a
    /// wrong embedding path.
    #[tokio::test]
    async fn home_page_is_served_once_built() {
        let response = get("/").await;
        let built_page = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/dist/index.html");
        if !std::path::Path::new(built_page).exists() {
            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
            return;
        }
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "text/html");
    }
}
