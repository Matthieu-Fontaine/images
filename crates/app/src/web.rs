//! HTTP layer: the JSON API and the interface embedded in the executable.

mod api;
mod assets;
mod protection;

use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::{Router, middleware};

use crate::faces::{FaceAnalyser, LoadFinder};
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
    faces: Arc<FaceAnalyser>,
    thumbnails: Arc<ThumbnailCache>,
    data_dir: Arc<Path>,
}

impl AppState {
    pub fn new(
        store: Store,
        scanner: Arc<Scanner>,
        load_finder: LoadFinder,
        data_dir: &Path,
        faces_dir: &Path,
    ) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
            importer: Arc::new(Importer::new(data_dir, Arc::clone(&scanner))),
            scanner,
            faces: Arc::new(FaceAnalyser::new(data_dir, faces_dir, load_finder)),
            thumbnails: Arc::new(ThumbnailCache::new(data_dir)),
            data_dir: data_dir.into(),
        }
    }

    /// To stop it with the application.
    pub fn importer(&self) -> Arc<Importer> {
        Arc::clone(&self.importer)
    }

    /// Same.
    pub fn faces(&self) -> Arc<FaceAnalyser> {
        Arc::clone(&self.faces)
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .nest("/api", api::router(state))
        .fallback(assets::serve)
        // Added last, so that it covers every route above.
        .layer(middleware::from_fn(protection::protect))
}
