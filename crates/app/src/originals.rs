//! The user's files. Only this module touches them, and only to read.

use std::fs::{self, File, Metadata};
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use photo_core::inventory::{FileStamp, is_system_folder};
use photo_core::media_kind::MediaKind;
use photo_core::relative_path::RelativePath;
use walkdir::{DirEntry, WalkDir};

/// Photos are read whole in memory; this bounds what a mislabelled file can use.
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;

/// How much of a video is in memory at once.
pub const BLOCK_BYTES: usize = 1024 * 1024;

/// Something met while walking a folder.
#[derive(Debug)]
pub enum Found {
    Media {
        kind: MediaKind,
        path: RelativePath,
        stamp: FileStamp,
    },
    /// Neither a photo nor a video: the application leaves it alone.
    Other {
        /// In lower case, without the dot.
        extension: Option<String>,
    },
    Issue(Issue),
    /// Only given by phones, which take long to go through: it shows that the
    /// listing goes on, and lets it be stopped.
    Folder(RelativePath),
}

/// A file or folder that could not be inventoried.
#[derive(Debug)]
pub struct Issue {
    /// Relative to the library root; empty if the root itself is concerned.
    pub path: String,
    pub reason: IssueReason,
}

#[derive(Debug, thiserror::Error)]
pub enum IssueReason {
    #[error("illisible ({0})")]
    Unreadable(io::Error),
    #[error("nom de fichier non valide en Unicode")]
    InvalidName,
    #[error("présent uniquement dans le cloud, non téléchargé")]
    NotDownloaded,
    #[error("fichier trop volumineux pour une photo")]
    TooLarge,
    #[error("modifié pendant la lecture")]
    ChangedWhileReading,
    #[error("modifié depuis le dernier scan")]
    ChangedSinceScan,
    #[error("fichier vide (0 octet)")]
    Empty,
}

/// Checks that the root is a folder whose content can be listed right now.
pub fn check_root(root: &Path) -> io::Result<()> {
    fs::read_dir(root).map(|_| ())
}

/// Where browsing the computer starts: the disks on Windows, `/` elsewhere.
pub fn disk_roots() -> Vec<PathBuf> {
    if cfg!(windows) {
        // A and B were floppy drives.
        ('C'..='Z')
            .map(|letter| PathBuf::from(format!("{letter}:\\")))
            .filter(|disk| disk.exists())
            .collect()
    } else {
        vec![PathBuf::from("/")]
    }
}

/// Folders directly inside `path`, in alphabetical order, without hidden and
/// system ones.
pub fn subfolders(path: &Path) -> io::Result<Vec<PathBuf>> {
    let mut folders = Vec::new();
    for entry in fs::read_dir(path)? {
        // One unreadable entry must not prevent choosing another folder.
        let Ok(entry) = entry else { continue };
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        let is_system = entry.file_name().to_str().is_some_and(is_system_folder);
        if is_folder && !is_system && !is_hidden(&entry) {
            folders.push(entry.path());
        }
    }
    folders.sort_by_key(|path| path.to_string_lossy().to_lowercase());
    Ok(folders)
}

/// Names of everything directly inside `path`, in no particular order.
pub fn entry_names(path: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(path)? {
        names.extend(entry?.file_name().into_string());
    }
    Ok(names)
}

#[cfg(windows)]
fn is_hidden(entry: &fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    entry
        .metadata()
        .is_ok_and(|metadata| metadata.file_attributes() & HIDDEN != 0)
}

#[cfg(not(windows))]
fn is_hidden(entry: &fs::DirEntry) -> bool {
    entry.file_name().to_string_lossy().starts_with('.')
}

/// Reads the whole content of a photo.
pub fn read(root: &Path, path: &RelativePath) -> Result<Vec<u8>, IssueReason> {
    read_stable(&mut open_photo(root, path)?).map_err(IssueReason::Unreadable)?
}

/// Same, for a photo that must still have the content the index knows.
pub fn read_expected(
    root: &Path,
    path: &RelativePath,
    hash: &blake3::Hash,
) -> Result<Vec<u8>, IssueReason> {
    let content = read(root, path)?;
    if blake3::hash(&content) == *hash {
        Ok(content)
    } else {
        Err(IssueReason::ChangedSinceScan)
    }
}

/// Lets `look` read the part of a photo it needs, usually its header.
pub fn read_part<T>(
    root: &Path,
    path: &RelativePath,
    look: impl FnOnce(&mut BufReader<File>) -> io::Result<T>,
) -> Result<T, IssueReason> {
    let mut reader = BufReader::new(open_photo(root, path)?);
    // Not compared with the index: Windows can give another date for an open
    // file than for its entry in the folder. A change made since the inventory
    // is seen by the next one, which forgets the answer.
    let before = stamp(reader.get_ref()).map_err(IssueReason::Unreadable)?;
    let answer = look(&mut reader).map_err(IssueReason::Unreadable)?;
    let after = stamp(reader.get_ref()).map_err(IssueReason::Unreadable)?;
    if before == after {
        Ok(answer)
    } else {
        Err(IssueReason::ChangedWhileReading)
    }
}

/// Reads a file of any size, one block after the other, until its end or until
/// `each` asks to stop. The blocks are only worth something if the answer is
/// `Continue`: otherwise some are missing, or come from two versions of the file.
pub fn read_blocks(
    root: &Path,
    path: &RelativePath,
    mut each: impl FnMut(&[u8]) -> ControlFlow<()>,
) -> Result<ControlFlow<()>, IssueReason> {
    let (mut file, _) = open(root, path)?;
    let before = stamp(&file).map_err(IssueReason::Unreadable)?;
    let mut block = vec![0; BLOCK_BYTES];
    let mut total = 0;
    loop {
        let length = match file.read(&mut block) {
            Ok(0) => break,
            Ok(length) => length,
            // The system may interrupt a read for no reason of ours.
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(IssueReason::Unreadable(error)),
        };
        total += length as u64;
        if each(&block[..length]).is_break() {
            return Ok(ControlFlow::Break(()));
        }
    }
    let after = stamp(&file).map_err(IssueReason::Unreadable)?;
    if before == after && total == after.size {
        Ok(ControlFlow::Continue(()))
    } else {
        Err(IssueReason::ChangedWhileReading)
    }
}

/// Where a file is on the disk, for a program that reads it by itself. It must
/// still be the one the index knows.
pub fn unchanged_file(
    root: &Path,
    path: &RelativePath,
    known: FileStamp,
) -> Result<PathBuf, IssueReason> {
    let (native, metadata) = locate(root, path)?;
    if stamp_from(&metadata).map_err(IssueReason::Unreadable)? != known {
        return Err(IssueReason::ChangedSinceScan);
    }
    Ok(native)
}

/// Reads `length` bytes from `start`, for the player of the interface. The file
/// must still be the one the index knows: its size and date are compared, since
/// computing its hash again would take minutes.
pub fn read_range(
    root: &Path,
    path: &RelativePath,
    known: FileStamp,
    start: u64,
    length: usize,
) -> Result<Vec<u8>, IssueReason> {
    let (mut file, metadata) = open(root, path)?;
    if stamp_from(&metadata).map_err(IssueReason::Unreadable)? != known {
        return Err(IssueReason::ChangedSinceScan);
    }
    let mut content = vec![0; length];
    file.seek(SeekFrom::Start(start))
        .and_then(|_| file.read_exact(&mut content))
        .map_err(IssueReason::Unreadable)?;
    Ok(content)
}

fn stamp(file: &File) -> io::Result<FileStamp> {
    stamp_from(&file.metadata()?)
}

fn stamp_from(metadata: &Metadata) -> io::Result<FileStamp> {
    Ok(FileStamp::new(metadata.len(), metadata.modified()?))
}

/// Opens a file that is about to be held in memory.
fn open_photo(root: &Path, path: &RelativePath) -> Result<File, IssueReason> {
    let (file, metadata) = open(root, path)?;
    if metadata.len() > MAX_FILE_BYTES {
        return Err(IssueReason::TooLarge);
    }
    Ok(file)
}

/// The file, open for reading only, and what its folder says about it.
fn open(root: &Path, path: &RelativePath) -> Result<(File, Metadata), IssueReason> {
    let (native, metadata) = locate(root, path)?;
    // File::open gives read-only access.
    let file = File::open(&native).map_err(IssueReason::Unreadable)?;
    Ok((file, metadata))
}

/// Checks that the file can be opened, without doing it.
fn locate(root: &Path, path: &RelativePath) -> Result<(PathBuf, Metadata), IssueReason> {
    let native = path.under(root);

    // The file may have changed nature since the inventory, so check again
    // before opening it. symlink_metadata does not follow links.
    let metadata = fs::symlink_metadata(&native).map_err(IssueReason::Unreadable)?;
    if !metadata.is_file() {
        let error = io::Error::other("ce n'est plus un fichier ordinaire");
        return Err(IssueReason::Unreadable(error));
    }
    if is_cloud_only(&metadata) {
        return Err(IssueReason::NotDownloaded);
    }
    Ok((native, metadata))
}

/// Reads an open file, refusing a mix of two versions if another program is
/// writing to it at the same time.
fn read_stable(file: &mut File) -> io::Result<Result<Vec<u8>, IssueReason>> {
    let before = file.metadata()?;
    let mut content = Vec::new();
    file.take(MAX_FILE_BYTES).read_to_end(&mut content)?;
    let after = file.metadata()?;

    let unchanged = before.len() == after.len()
        && before.modified()? == after.modified()?
        && content.len() as u64 == after.len();
    Ok(if unchanged {
        Ok(content)
    } else {
        Err(IssueReason::ChangedWhileReading)
    })
}

/// Walks a folder without opening any file: names, sizes and dates come from
/// the folders. Symbolic links are not followed. `excluded` is the application's
/// own data folder, whose thumbnails must not be taken for photos.
pub fn walk<'a>(root: &'a Path, excluded: &'a Path) -> impl Iterator<Item = Found> + 'a {
    WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(move |entry| !is_skipped_folder(entry, excluded))
        .filter_map(move |entry| match entry {
            Ok(entry) => inspect(root, &entry),
            Err(error) => {
                // No path means we cannot tell what is concerned: assume everything.
                let path = error.path().unwrap_or(root).to_owned();
                Some(issue(root, &path, IssueReason::Unreadable(io_error(error))))
            }
        })
}

fn is_skipped_folder(entry: &DirEntry, excluded: &Path) -> bool {
    // Depth 0 is the root itself, which the user chose explicitly.
    entry.depth() > 0
        && entry.file_type().is_dir()
        && (entry.path() == excluded || entry.file_name().to_str().is_some_and(is_system_folder))
}

fn inspect(root: &Path, entry: &DirEntry) -> Option<Found> {
    // False for folders, and for links since they are not followed.
    if !entry.file_type().is_file() {
        return None;
    }
    let path = entry.path();
    let extension = path.extension().and_then(|extension| extension.to_str());
    let Some(kind) = extension.and_then(MediaKind::from_extension) else {
        return Some(Found::Other {
            extension: extension.map(str::to_lowercase),
        });
    };

    let Some(relative) = path.strip_prefix(root).ok().and_then(RelativePath::new) else {
        return Some(issue(root, path, IssueReason::InvalidName));
    };
    let stamp = entry.metadata().map_err(io_error).and_then(|metadata| {
        let stamp = FileStamp::new(metadata.len(), metadata.modified()?);
        Ok((stamp, is_cloud_only(&metadata)))
    });
    Some(match stamp {
        Ok((_, true)) => issue(root, path, IssueReason::NotDownloaded),
        Ok((stamp, false)) => Found::Media {
            kind,
            path: relative,
            stamp,
        },
        Err(error) => issue(root, path, IssueReason::Unreadable(error)),
    })
}

/// Keeps the system's own message, without the full path walkdir adds to it.
fn io_error(error: walkdir::Error) -> io::Error {
    let description = error.to_string();
    error
        .into_io_error()
        .unwrap_or_else(|| io::Error::other(description))
}

fn issue(root: &Path, path: &Path, reason: IssueReason) -> Found {
    let relative = path.strip_prefix(root).unwrap_or(path);
    let path = match RelativePath::new(relative) {
        Some(relative) => relative.as_str().to_owned(),
        None => relative.to_string_lossy().into_owned(),
    };
    Found::Issue(Issue { path, reason })
}

/// Reading a OneDrive placeholder would download it: slow, and it would use the
/// Internet without the user asking.
#[cfg(windows)]
fn is_cloud_only(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    metadata.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

#[cfg(not(windows))]
fn is_cloud_only(_metadata: &Metadata) -> bool {
    false
}
