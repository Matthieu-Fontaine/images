//! HTTP layer: the JSON API and the interface embedded in the executable.

mod api;
mod assets;
mod protection;

use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::{Router, middleware};

use crate::import::Importer;
use crate::scan::Scanner;
use crate::store::Store;
use crate::thumbnails::ThumbnailCache;

/// What the request handlers share. Cloning only copies the pointers.
#[derive(Clone)]
pub struct AppState {
    store: Arc<Mutex<Store>>,
    scanner: Arc<Scanner>,
    importer: Arc<Importer>,
    thumbnails: Arc<ThumbnailCache>,
    data_dir: Arc<Path>,
}

impl AppState {
    pub fn new(store: Store, scanner: Arc<Scanner>, data_dir: &Path) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
            importer: Arc::new(Importer::new(data_dir, Arc::clone(&scanner))),
            scanner,
            thumbnails: Arc::new(ThumbnailCache::new(data_dir)),
            data_dir: data_dir.into(),
        }
    }

    /// To stop it with the application.
    pub fn importer(&self) -> Arc<Importer> {
        Arc::clone(&self.importer)
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .nest("/api", api::router(state))
        .fallback(assets::serve)
        // Added last, so that it covers every route above.
        .layer(middleware::from_fn(protection::protect))
}
