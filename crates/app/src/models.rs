//! Files of the models that recognise what is in photos. They are installed
//! apart: too large for the repository, and the application never downloads
//! anything.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use photo_core::display_path::display_path;
use rten::{Model, RunOptions, ThreadPool};

/// Relative to the current folder, like the data of the application.
pub const FOLDER: &str = ".local/models";

/// A model this version of the application knows how to use.
pub struct ModelFile {
    pub name: &'static str,
    /// BLAKE3 hash of its content. Another model, even under the same name,
    /// would give answers that cannot be compared with those already saved.
    pub hash: &'static str,
}

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("le modèle {name} est absent du dossier {}", display_path(&folder.to_string_lossy()))]
    Missing { name: &'static str, folder: PathBuf },
    #[error("le modèle {name} est illisible ({source})")]
    Unreadable {
        name: &'static str,
        source: io::Error,
    },
    #[error("le fichier {0} n'est pas le modèle attendu, ou il est abîmé")]
    Unexpected(&'static str),
    #[error("le modèle {name} ne peut pas être utilisé ({reason})")]
    Unusable { name: &'static str, reason: String },
}

thread_local! {
    static ONE_CORE: Arc<ThreadPool> = Arc::new(ThreadPool::with_num_threads(1));
}

/// Keeps a model on one core. By itself it would use all of them, and badly:
/// several photos at once, each on its core, go twice as fast. It also leaves
/// the other cores alone.
pub fn on_one_core() -> RunOptions {
    RunOptions::default().with_thread_pool(Some(ONE_CORE.with(Arc::clone)))
}

/// Reads a model and checks that it is the expected one.
pub fn load(folder: &Path, file: &ModelFile) -> Result<Model, ModelError> {
    let name = file.name;
    let content = fs::read(folder.join(name)).map_err(|source| match source.kind() {
        ErrorKind::NotFound => ModelError::Missing {
            name,
            folder: std::path::absolute(folder).unwrap_or_else(|_| folder.to_owned()),
        },
        _ => ModelError::Unreadable { name, source },
    })?;
    if blake3::hash(&content).to_hex().as_str() != file.hash {
        return Err(ModelError::Unexpected(name));
    }
    Model::load(content).map_err(|error| ModelError::Unusable {
        name,
        reason: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestFolder;

    const FILE: ModelFile = ModelFile {
        name: "model.onnx",
        // Hash of an empty file.
        hash: "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262",
    };

    #[test]
    fn only_the_expected_file_is_accepted() {
        let folder = TestFolder::new();
        let load = || load(folder.path(), &FILE).err().unwrap();
        assert!(matches!(load(), ModelError::Missing { .. }));

        folder.write("model.onnx", b"another model");
        assert!(matches!(load(), ModelError::Unexpected(_)));

        // The right file, but not one that can run.
        folder.write("model.onnx", b"");
        assert!(matches!(load(), ModelError::Unusable { .. }));
    }
}
