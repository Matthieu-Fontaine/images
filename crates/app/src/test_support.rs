//! Temporary folders for tests. Tests never touch the real collection.
#![expect(
    clippy::disallowed_methods,
    reason = "tests build and alter their own temporary files"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tempfile::TempDir;

/// A folder deleted with its content at the end of the test.
pub struct TestFolder(TempDir);

impl TestFolder {
    pub fn new() -> Self {
        // Temporary files stay inside the project, except on Linux where the
        // project may sit on a Windows disk, slow to access from WSL.
        let folder = if cfg!(windows) {
            let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/tmp");
            fs::create_dir_all(&parent).unwrap();
            tempfile::tempdir_in(parent)
        } else {
            tempfile::tempdir()
        };
        Self(folder.unwrap())
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }

    pub fn write(&self, relative: &str, content: &[u8]) {
        let path = self.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    pub fn rename(&self, from: &str, to: &str) {
        fs::rename(self.path().join(from), self.path().join(to)).unwrap();
    }

    pub fn set_modified(&self, relative: &str, seconds_since_1970: u64) {
        let file = fs::File::options()
            .write(true)
            .open(self.path().join(relative))
            .unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds_since_1970))
            .unwrap();
    }

    #[cfg(unix)]
    pub fn set_mode(&self, relative: &str, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(self.path().join(relative), fs::Permissions::from_mode(mode)).unwrap();
    }

    /// Path, content and modification date of every file, in a stable order.
    pub fn snapshot(&self) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
        walkdir::WalkDir::new(self.path())
            .sort_by_file_name()
            .into_iter()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.file_type().is_file())
            .map(|entry| {
                let content = fs::read(entry.path()).unwrap();
                let modified = entry.path().metadata().unwrap().modified().unwrap();
                (entry.into_path(), content, modified)
            })
            .collect()
    }
}
