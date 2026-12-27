//! Keeps other websites away from the local server.
//!
//! Listening on 127.0.0.1 stops other machines, but not a malicious page opened
//! in the user's own browser, which can send requests to this address too.

use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// Forbids the browser from contacting any other server, so that a forgotten
/// CDN link or remote font fails visibly instead of silently using the Internet.
const CONTENT_SECURITY_POLICY: HeaderValue =
    HeaderValue::from_static("default-src 'self'; frame-ancestors 'none'");

pub async fn protect(request: Request, next: Next) -> Response {
    let is_api = request.uri().path().starts_with("/api/");
    let mut response = if is_allowed(request.headers(), is_api) {
        next.run(request).await
    } else {
        (StatusCode::FORBIDDEN, "Requête refusée.").into_response()
    };
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY, CONTENT_SECURITY_POLICY);
    // Browsers must trust the declared type instead of guessing another one.
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

fn is_allowed(headers: &HeaderMap, is_api: bool) -> bool {
    let text = |name: &str| headers.get(name).map(|value| value.to_str().unwrap_or(""));

    // A hostile domain can be made to point to 127.0.0.1 ("DNS rebinding"). The
    // browser then sends that domain here, which gives it away.
    let Some(host) = text("host") else {
        return false;
    };
    let name = host.rsplit_once(':').map_or(host, |(name, _port)| name);
    if !matches!(name, "127.0.0.1" | "localhost") {
        return false;
    }

    // Browsers name the page a request comes from; it must be ours. Programs
    // other than browsers send neither header, and already have local access.
    let same_origin = text("origin").is_none_or(|origin| origin == format!("http://{host}"));
    // Following a link to the interface from elsewhere is fine, using its API is
    // not. "none" is an address typed by the user.
    let same_site =
        !is_api || text("sec-fetch-site").is_none_or(|site| matches!(site, "same-origin" | "none"));
    same_origin && same_site
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(is_api: bool, pairs: &[(&'static str, &'static str)]) -> bool {
        let headers = pairs
            .iter()
            .map(|(name, value)| (name.parse().unwrap(), HeaderValue::from_static(value)))
            .collect();
        is_allowed(&headers, is_api)
    }

    #[test]
    fn accepts_the_interface_and_local_programs() {
        let host = ("host", "127.0.0.1:8420");
        assert!(allowed(true, &[host]));
        assert!(allowed(true, &[("host", "localhost:8420")]));
        assert!(allowed(
            true,
            &[
                host,
                ("origin", "http://127.0.0.1:8420"),
                ("sec-fetch-site", "same-origin")
            ]
        ));
        assert!(allowed(true, &[host, ("sec-fetch-site", "none")]));
        // A link from another site may open the page, but not the API.
        assert!(allowed(false, &[host, ("sec-fetch-site", "cross-site")]));
    }

    #[test]
    fn refuses_other_websites() {
        let host = ("host", "127.0.0.1:8420");
        assert!(!allowed(true, &[]));
        assert!(!allowed(true, &[("host", "evil.example:8420")]));
        assert!(!allowed(true, &[("host", "127.0.0.1.evil.example")]));
        assert!(!allowed(true, &[host, ("origin", "https://evil.example")]));
        // Another program's page on the same machine is another website.
        assert!(!allowed(true, &[host, ("origin", "http://127.0.0.1:3000")]));
        assert!(!allowed(true, &[host, ("origin", "null")]));
        assert!(!allowed(true, &[host, ("sec-fetch-site", "cross-site")]));
        assert!(!allowed(true, &[host, ("sec-fetch-site", "same-site")]));
    }
}
