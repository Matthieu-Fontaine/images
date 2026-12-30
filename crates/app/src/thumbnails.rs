//! Thumbnail files, in the application's data folder. They can all be rebuilt.
#![expect(
    clippy::disallowed_methods,
    reason = "writes thumbnails, only inside the application's data folder"
)]

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub struct ThumbnailCache {
    folder: PathBuf,
    /// Gives each temporary file its own name, as several threads write at once.
    next_temporary: AtomicU64,
}

impl ThumbnailCache {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            folder: data_dir.join("thumbnails"),
            next_temporary: AtomicU64::new(0),
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Naming thumbnails after the content lets identical photos share one, and
    /// a moved photo keep its own.
    pub fn path(&self, hash: &blake3::Hash) -> PathBuf {
        let name = hash.to_hex();
        // Spread over 256 folders: very large ones are slow on some systems.
        self.folder.join(&name[..2]).join(format!("{name}.jpg"))
    }

    pub fn contains(&self, hash: &blake3::Hash) -> bool {
        self.path(hash).is_file()
    }

    pub fn read(&self, hash: &blake3::Hash) -> io::Result<Vec<u8>> {
        fs::read(self.path(hash))
    }

    pub fn save(&self, hash: &blake3::Hash, content: &[u8]) -> io::Result<()> {
        if self.contains(hash) {
            return Ok(());
        }
        let path = self.path(hash);
        let number = self.next_temporary.fetch_add(1, Ordering::Relaxed);
        let temporary = path.with_extension(format!("{number}.tmp"));
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        // Written aside then renamed, so that an interruption never leaves half
        // a thumbnail under its final name.
        let mut file = File::create(&temporary)?;
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, &path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestFolder;

    #[test]
    fn saves_once_and_leaves_no_temporary_file() {
        let folder = TestFolder::new();
        let cache = ThumbnailCache::new(folder.path());
        let hash = blake3::hash(b"photo");
        cache.save(&hash, b"first").unwrap();
        cache.save(&hash, b"second").unwrap();

        let files = folder.snapshot();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, cache.path(&hash));
        assert_eq!(files[0].1, b"first");
    }
}
