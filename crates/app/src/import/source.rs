//! What an import needs from the place it reads, whatever that place is.

use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use photo_core::display_path::display_path;
use photo_core::inventory::FileStamp;
use photo_core::relative_path::RelativePath;

use crate::originals::{self, Found, IssueReason};

/// A place whose photos and videos can be copied into the library. Nothing here
/// can change it: a source is only listed and read.
///
/// Paths are relative to the source. `Send` lets the import run in its own
/// thread.
pub trait Source: Send {
    /// What to call it in the library, when a folder is made for it.
    fn name(&self) -> String;

    /// Whether that folder is made even when there is no other source.
    fn always_named(&self) -> bool {
        false
    }

    /// How the user knows it, in a list.
    fn shown(&self) -> String;

    /// Where one of its files is, for the user.
    fn shown_file(&self, path: &str) -> String;

    /// Names it in a sentence: "le dossier « E:\ »".
    fn described(&self) -> String;

    /// Whether it can be read right now. Tells one bad file from an unplugged
    /// source, which must stop everything.
    fn check(&self) -> io::Result<()>;

    /// Everything it contains, without opening any file.
    fn files(&self) -> Box<dyn Iterator<Item = Found> + '_>;

    /// Refuses a file that is no longer the one that was listed.
    fn check_unchanged(&self, path: &RelativePath, known: FileStamp) -> Result<(), IssueReason>;

    /// Reads a file block by block, like [`originals::read_blocks`]: unless the
    /// answer is `Continue`, the blocks are worth nothing.
    fn read_blocks(
        &self,
        path: &RelativePath,
        each: &mut dyn FnMut(&[u8]) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>, IssueReason>;

    /// The content of a file already read during another import, if this source
    /// remembers it and the file has not changed since.
    fn known_hash(&self, _path: &RelativePath, _stamp: FileStamp) -> Option<blake3::Hash> {
        None
    }

    /// How many [`Found::Folder`] the latest whole listing gave, to show how far
    /// this one has got.
    fn expected_folders(&self) -> Option<usize> {
        None
    }

    /// Called once a file has been read to its end.
    fn remember(&self, _path: &RelativePath, _stamp: FileStamp, _hash: &blake3::Hash) {}
}

/// A folder of the computer: hard disk, USB stick, memory card.
pub struct Folder {
    root: PathBuf,
    /// The application's own folder, whose thumbnails are not photos.
    data_dir: PathBuf,
}

impl Folder {
    pub fn new(root: PathBuf, data_dir: &Path) -> Self {
        Self {
            root,
            data_dir: data_dir.to_owned(),
        }
    }
}

impl Source for Folder {
    fn name(&self) -> String {
        match self.root.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            // A whole disk, whose letter Windows does not give as a name.
            None => {
                let letter: String = self
                    .shown()
                    .chars()
                    .filter(|character| character.is_alphanumeric())
                    .collect();
                format!("Disque {letter}").trim_end().to_owned()
            }
        }
    }

    fn shown(&self) -> String {
        shown(&self.root)
    }

    fn shown_file(&self, path: &str) -> String {
        let mut whole = self.root.clone();
        // One name at a time, to get the separators of this system.
        whole.extend(path.split('/').filter(|name| !name.is_empty()));
        shown(&whole)
    }

    fn described(&self) -> String {
        described_folder(&self.root)
    }

    fn check(&self) -> io::Result<()> {
        originals::check_root(&self.root)
    }

    fn files(&self) -> Box<dyn Iterator<Item = Found> + '_> {
        Box::new(originals::walk(&self.root, &self.data_dir))
    }

    fn check_unchanged(&self, path: &RelativePath, known: FileStamp) -> Result<(), IssueReason> {
        originals::unchanged_file(&self.root, path, known).map(|_| ())
    }

    fn read_blocks(
        &self,
        path: &RelativePath,
        each: &mut dyn FnMut(&[u8]) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>, IssueReason> {
        originals::read_blocks(&self.root, path, each)
    }
}

/// A path as the user knows it.
pub fn shown(path: &Path) -> String {
    display_path(&path.to_string_lossy())
}

/// Names a folder in a sentence.
pub fn described_folder(path: &Path) -> String {
    format!("le dossier « {} »", shown(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_shown_with_the_separators_of_the_system() {
        let root = std::env::temp_dir();
        let folder = Folder::new(root.clone(), Path::new("data"));
        let expected = root.join("DCIM").join("a.jpg");
        assert_eq!(folder.shown_file("DCIM/a.jpg"), shown(&expected));
        // The folder itself, when it cannot be read.
        assert_eq!(folder.shown_file(""), folder.shown());
    }
}
