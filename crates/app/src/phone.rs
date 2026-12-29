//! Android phones plugged into the computer. The only module that talks to them,
//! through `mtp-rs`, and only to list and read.
//!
//! That library can also delete, rename and send files, and has no read-only
//! mode: `clippy.toml` refuses those functions everywhere, without exception.

mod clock;
mod memory;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::io;
use std::ops::ControlFlow;
use std::path::Path;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use mtp_rs::{ByteRange, DEFAULT_CANCEL_TIMEOUT, MtpDevice, ObjectHandle, ObjectInfo, Storage};
use photo_core::android::leftover;
use photo_core::inventory::FileStamp;
use photo_core::media_kind::MediaKind;
use photo_core::portable_name::numbered_name;
use photo_core::relative_path::RelativePath;
use tokio::runtime::{Builder, Runtime};
use tokio::time::timeout;

use crate::import::Source;
use crate::originals::{Found, Issue, IssueReason};
use clock::LocalClock;
use memory::Memory;

/// How long to wait for one answer. A folder of thousands of photos took 40
/// seconds on a real phone. Windows sometimes blocks for minutes: giving up then
/// loses nothing, since importing again copies only what is missing.
const PATIENCE: Duration = Duration::from_secs(120);

/// Same, only to know whether the phone is still there.
const SHORT_PATIENCE: Duration = Duration::from_secs(10);

/// Same, to introduce a phone that has just been plugged in. The page asks again.
const CARD_PATIENCE: Duration = Duration::from_secs(30);

/// How long a request already sent may still take once the user wants to stop.
/// Leaving a phone in the middle of an answer can block it.
const LAST_CHANCE: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 5_000 });

/// How often to look whether the user wants to stop.
const TICK: Duration = Duration::from_millis(200);

/// Why a phone cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum PhoneError {
    #[error("ce téléphone n'est plus branché")]
    NotFound,
    /// Until the user allows it on its screen, a phone shows no storage.
    #[error("déverrouillez le téléphone et choisissez « Transfert de fichiers » sur son écran")]
    NotAllowed,
    #[error("la lecture du téléphone a échoué ({0})")]
    Failed(#[from] io::Error),
}

/// A phone that can be opened. Nothing has been asked to it yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugged {
    /// The USB port, which tells apart two phones of the same model.
    pub location: u64,
    /// Given by the manufacturer. The same whatever the port.
    pub serial: Option<String>,
    /// As the USB port gives it: the phone itself knows more, once open.
    brand: Option<String>,
}

impl Plugged {
    /// Recognises it from one request of the page to the next.
    pub fn id(&self) -> String {
        match &self.serial {
            Some(serial) => serial.clone(),
            None => format!("port-{}", self.location),
        }
    }

    pub fn name(&self) -> String {
        let brand = tidy_brand(self.brand.as_deref().unwrap_or_default());
        format!("Téléphone {brand}").trim_end().to_owned()
    }
}

/// The phones plugged into this computer.
pub fn plugged() -> Result<Vec<Plugged>, PhoneError> {
    // A Linux without any USB port, like a virtual machine, has no phone. The
    // library would call it an error.
    if cfg!(target_os = "linux") && !Path::new("/sys/bus/usb/devices").exists() {
        return Ok(Vec::new());
    }
    let devices = MtpDevice::list_devices().map_err(described_error)?;
    Ok(devices.into_iter().map(Plugged::from).collect())
}

impl From<mtp_rs::MtpDeviceInfo> for Plugged {
    fn from(device: mtp_rs::MtpDeviceInfo) -> Self {
        Self {
            location: device.location_id,
            serial: device.serial_number,
            brand: device.manufacturer,
        }
    }
}

/// What the user sees of a phone before deciding to read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub name: String,
    pub bytes_used: u64,
    pub bytes_total: u64,
}

/// Opens a phone just long enough to introduce it. No folder is listed.
pub fn introduce(plugged: &Plugged) -> Result<Card, PhoneError> {
    let opening = MtpDevice::open_by_location(plugged.location);
    Phone::open_with(opening, None, Arc::default(), CARD_PATIENCE).map(|phone| phone.card())
}

/// An open phone, seen as a source of an import.
pub struct Phone {
    name: String,
    storages: Vec<PhoneStorage>,
    device: MtpDevice,
    /// `mtp-rs` is asynchronous and the import is not: this runs one request
    /// after the other, in the thread that asks.
    runtime: Requests,
    clock: LocalClock,
    /// Absent if the phone has no serial number, or if its file cannot be opened:
    /// everything is then read again.
    memory: Option<Memory>,
    /// What the listing found. A phone knows its files by number, not by path.
    known: RefCell<HashMap<String, KnownObject>>,
    /// Set once it has stopped answering. Asking again would mean waiting again.
    lost: Cell<bool>,
}

struct PhoneStorage {
    /// Empty when the phone has only one, whose name says nothing.
    folder: RelativePath,
    storage: Storage,
}

#[derive(Clone, Copy)]
struct KnownObject {
    /// Position in [`Phone::storages`].
    storage: usize,
    handle: ObjectHandle,
    stamp: FileStamp,
}

impl Phone {
    /// Setting `stop` gives up the request being answered. The phone cannot be
    /// used after that.
    pub fn open(
        plugged: &Plugged,
        data_dir: &Path,
        stop: Arc<AtomicBool>,
    ) -> Result<Self, PhoneError> {
        let memory = plugged.serial.as_deref();
        let memory = memory.and_then(|serial| Memory::open(data_dir, serial).ok());
        let opening = MtpDevice::open_by_location(plugged.location);
        Self::open_with(opening, memory, stop, PATIENCE)
    }

    /// Lets the tests open a phone that does not exist.
    fn open_with(
        opening: impl Future<Output = Result<MtpDevice, mtp_rs::Error>>,
        memory: Option<Memory>,
        stop: Arc<AtomicBool>,
        patience: Duration,
    ) -> Result<Self, PhoneError> {
        let runtime = Requests::new(stop)?;
        let device = runtime
            .answer(patience, opening)
            .map_err(|error| match error {
                Failure::Refused(mtp_rs::Error::NoDevice) => PhoneError::NotFound,
                error => PhoneError::Failed(error.into()),
            })?;
        let storages = runtime
            .answer(patience, device.storages())
            .map_err(io::Error::from)?;
        if storages.is_empty() {
            return Err(PhoneError::NotAllowed);
        }
        let info = device.device_info();
        Ok(Self {
            name: phone_name(&info.manufacturer, &info.model),
            storages: with_folders(storages),
            clock: LocalClock::new().map_err(io::Error::other)?,
            device,
            runtime,
            memory,
            known: RefCell::default(),
            lost: Cell::new(false),
        })
    }

    /// Memory card included.
    fn card(&self) -> Card {
        let storages = || self.storages.iter().map(|storage| storage.storage.info());
        let bytes_total = storages().map(|info| info.total_capacity).sum();
        let free: u64 = storages().map(|info| info.free_space).sum();
        Card {
            name: self.name.clone(),
            bytes_used: u64::saturating_sub(bytes_total, free),
            bytes_total,
        }
    }

    /// Asks one thing to the phone. Once it is gone, answers without asking.
    fn ask<T>(
        &self,
        patience: Duration,
        request: impl Future<Output = Result<T, mtp_rs::Error>>,
    ) -> io::Result<T> {
        if self.lost.get() {
            return Err(Failure::Silent.into());
        }
        self.runtime.answer(patience, request).map_err(|failure| {
            if failure.is_final() {
                self.lost.set(true);
            }
            failure.into()
        })
    }

    fn known(&self, path: &RelativePath) -> Result<KnownObject, IssueReason> {
        let known = self.known.borrow().get(path.as_str()).copied();
        known.ok_or_else(|| IssueReason::Unreadable(io::ErrorKind::NotFound.into()))
    }

    /// What the phone says about a file now. Another name under the same number
    /// is another file.
    fn is_unchanged(&self, path: &RelativePath, known: KnownObject) -> io::Result<bool> {
        let storage = &self.storages[known.storage].storage;
        let now = self.ask(PATIENCE, storage.get_object_info(known.handle))?;
        Ok(now.filename == path.file_name() && self.stamp(&now)? == known.stamp)
    }

    fn stamp(&self, object: &ObjectInfo) -> io::Result<FileStamp> {
        let seconds = match object.modified.or(object.created) {
            Some(date) => self
                .clock
                .seconds_since_1970(date)
                .map_err(io::Error::other)?,
            None => None,
        };
        Ok(FileStamp {
            size: object.size,
            // Without a date, 1970 is visibly wrong, whereas today would look right.
            modified_ns: seconds.unwrap_or(0).saturating_mul(1_000_000_000),
        })
    }

    /// Reads one folder: its files go to `found`, its folders to `folders`.
    fn list(&self, folder: &PhoneFolder, folders: &mut Vec<PhoneFolder>, found: &mut Vec<Found>) {
        let issue = |path: &RelativePath, reason| {
            Found::Issue(Issue {
                path: path.to_string(),
                reason,
            })
        };
        let storage = &self.storages[folder.storage].storage;
        let listed = match self.ask(PATIENCE, storage.collect_objects(folder.handle)) {
            Ok(listed) => listed,
            Err(error) => {
                found.push(issue(&folder.path, IssueReason::Unreadable(error)));
                return;
            }
        };
        for skipped in listed.skipped {
            let error = Failure::Refused(skipped.error).into();
            found.push(issue(&folder.path, IssueReason::Unreadable(error)));
        }
        for object in listed.objects {
            let Some(path) = folder.path.foreign_child(&object.filename) else {
                found.push(issue(&folder.path, IssueReason::InvalidName));
                continue;
            };
            if object.is_folder() {
                found.push(Found::Folder(path.clone()));
                // Thousands of files, slow to list for nothing.
                if leftover(&object.filename).is_some() {
                    continue;
                }
                folders.push(PhoneFolder {
                    storage: folder.storage,
                    handle: Some(object.handle),
                    path,
                });
                continue;
            }
            let extension = Path::new(&object.filename)
                .extension()
                .and_then(|extension| extension.to_str());
            let Some(kind) = extension.and_then(MediaKind::from_extension) else {
                found.push(Found::Other {
                    extension: extension.map(str::to_lowercase),
                });
                continue;
            };
            let stamp = match self.stamp(&object) {
                Ok(stamp) => stamp,
                Err(error) => {
                    found.push(issue(&path, IssueReason::Unreadable(error)));
                    continue;
                }
            };
            let known = KnownObject {
                storage: folder.storage,
                handle: object.handle,
                stamp,
            };
            self.known.borrow_mut().insert(path.to_string(), known);
            found.push(Found::Media { kind, path, stamp });
        }
    }
}

impl Source for Phone {
    fn name(&self) -> String {
        self.name.clone()
    }

    /// Two phones imported the same day stay easy to tell apart.
    fn always_named(&self) -> bool {
        true
    }

    fn shown(&self) -> String {
        self.name.clone()
    }

    fn shown_file(&self, path: &str) -> String {
        if path.is_empty() {
            return self.name.clone();
        }
        format!("{} : {path}", self.name)
    }

    fn described(&self) -> String {
        format!("le téléphone « {} »", self.name)
    }

    fn check(&self) -> io::Result<()> {
        let storages = self.ask(SHORT_PATIENCE, self.device.storages())?;
        if storages.is_empty() {
            return Err(io::Error::other(PhoneError::NotAllowed));
        }
        Ok(())
    }

    fn files(&self) -> Box<dyn Iterator<Item = Found> + '_> {
        self.known.borrow_mut().clear();
        let folders = self.storages.iter().enumerate().rev();
        Box::new(Listing {
            phone: self,
            folders: folders
                .map(|(index, storage)| PhoneFolder {
                    storage: index,
                    handle: None,
                    path: storage.folder.clone(),
                })
                .collect(),
            found: Vec::new(),
            met: 0,
        })
    }

    fn check_unchanged(&self, path: &RelativePath, known: FileStamp) -> Result<(), IssueReason> {
        let object = self.known(path)?;
        let unchanged = self.is_unchanged(path, object);
        if object.stamp == known && unchanged.map_err(IssueReason::Unreadable)? {
            Ok(())
        } else {
            Err(IssueReason::ChangedSinceScan)
        }
    }

    fn read_blocks(
        &self,
        path: &RelativePath,
        each: &mut dyn FnMut(&[u8]) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>, IssueReason> {
        let object = self.known(path)?;
        let storage = &self.storages[object.storage].storage;
        let download = storage.download(object.handle, ByteRange::Full);
        let mut download = self
            .ask(PATIENCE, download)
            .map_err(IssueReason::Unreadable)?;
        let mut total = 0;
        loop {
            // `next_chunk` gives an optional result, `ask` wants a result.
            let next = async { download.next_chunk().await.transpose() };
            let Some(block) = self.ask(PATIENCE, next).map_err(IssueReason::Unreadable)? else {
                break;
            };
            total += block.len() as u64;
            if each(&block).is_break() {
                // Leaves the phone ready for the next request. A failure here is
                // seen by that request.
                let _ = self.ask(PATIENCE, download.cancel(DEFAULT_CANCEL_TIMEOUT));
                return Ok(ControlFlow::Break(()));
            }
        }
        let unchanged = self.is_unchanged(path, object);
        if total == object.stamp.size && unchanged.map_err(IssueReason::Unreadable)? {
            Ok(ControlFlow::Continue(()))
        } else {
            Err(IssueReason::ChangedWhileReading)
        }
    }

    fn known_hash(&self, path: &RelativePath, stamp: FileStamp) -> Option<blake3::Hash> {
        self.memory.as_ref()?.hash(path, stamp)
    }

    fn expected_folders(&self) -> Option<usize> {
        self.memory.as_ref()?.folders()
    }

    fn remember(&self, path: &RelativePath, stamp: FileStamp, hash: &blake3::Hash) {
        if let Some(memory) = &self.memory {
            // At worst, this file is read again next time.
            let _ = memory.remember(path, stamp, hash);
        }
    }
}

struct PhoneFolder {
    storage: usize,
    /// `None` for the top of a storage.
    handle: Option<ObjectHandle>,
    path: RelativePath,
}

/// Goes through a phone folder by folder, as the import asks for files.
struct Listing<'a> {
    phone: &'a Phone,
    /// Still to be read, the next one last.
    folders: Vec<PhoneFolder>,
    /// Found in the latest folder, and not given yet.
    found: Vec<Found>,
    /// Number of folders given.
    met: usize,
}

impl Iterator for Listing<'_> {
    type Item = Found;

    fn next(&mut self) -> Option<Found> {
        while self.found.is_empty() {
            let Some(folder) = self.folders.pop() else {
                self.remember_folders();
                return None;
            };
            self.phone.list(&folder, &mut self.folders, &mut self.found);
        }
        let found = self.found.pop();
        if matches!(found, Some(Found::Folder(_))) {
            self.met += 1;
        }
        found
    }
}

impl Listing<'_> {
    /// Kept only if the phone answered to the end. At worst, the next listing
    /// has no estimate.
    fn remember_folders(&self) {
        if let Some(memory) = &self.phone.memory
            && !self.phone.lost.get()
        {
            let _ = memory.remember_folders(self.met);
        }
    }
}

/// Why a request brought nothing.
enum Failure {
    Refused(mtp_rs::Error),
    /// No answer in time.
    Silent,
    /// The user wants to stop.
    Stopped,
}

impl Failure {
    /// Whether the following requests would fail too.
    fn is_final(&self) -> bool {
        use mtp_rs::Error::{DeviceReset, Disconnected, NoDevice, Timeout};
        matches!(
            self,
            Self::Silent
                | Self::Stopped
                | Self::Refused(Disconnected | DeviceReset | NoDevice | Timeout)
        )
    }
}

impl From<Failure> for io::Error {
    fn from(failure: Failure) -> Self {
        use mtp_rs::Error;
        let error = match failure {
            Failure::Silent => return Self::other("il ne répond plus"),
            Failure::Stopped => return Self::other("lecture arrêtée"),
            Failure::Refused(error) => error,
        };
        match error {
            Error::Disconnected | Error::NoDevice => Self::other("il est débranché"),
            Error::Timeout | Error::DeviceReset => Self::other("il ne répond plus"),
            Error::ExclusiveAccess | Error::Busy => {
                Self::other("un autre programme utilise le téléphone")
            }
            Error::AccessDenied | Error::PermissionDenied => {
                Self::other("accès refusé par le téléphone ou par le système")
            }
            Error::NotFound | Error::StaleHandle => {
                Self::other("le fichier n'est plus sur le téléphone")
            }
            error => Self::other(error.to_string()),
        }
    }
}

fn described_error(error: mtp_rs::Error) -> io::Error {
    Failure::Refused(error).into()
}

/// Sends requests one after the other, and waits for each answer.
struct Requests {
    /// Only absent while being dropped.
    runtime: Option<Runtime>,
    stop: Arc<AtomicBool>,
}

impl Requests {
    fn new(stop: Arc<AtomicBool>) -> io::Result<Self> {
        let runtime = Builder::new_current_thread().enable_time().build()?;
        Ok(Self {
            runtime: Some(runtime),
            stop,
        })
    }

    fn answer<T>(
        &self,
        patience: Duration,
        request: impl Future<Output = Result<T, mtp_rs::Error>>,
    ) -> Result<T, Failure> {
        let Some(runtime) = &self.runtime else {
            return Err(Failure::Stopped);
        };
        runtime.block_on(async {
            let mut request = pin!(request);
            let start = Instant::now();
            let mut stopped = None;
            loop {
                if let Ok(answer) = timeout(TICK, &mut request).await {
                    return answer.map_err(Failure::Refused);
                }
                if self.stop.load(Ordering::Relaxed)
                    && stopped.get_or_insert_with(Instant::now).elapsed() >= LAST_CHANCE
                {
                    return Err(Failure::Stopped);
                }
                if start.elapsed() >= patience {
                    return Err(Failure::Silent);
                }
            }
        })
    }
}

impl Drop for Requests {
    /// The web server can drop a phone from its own asynchronous code, where
    /// waiting for the end of another runtime is forbidden and would panic.
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

/// "samsung" and "SM-S911B" give "Samsung SM-S911B".
fn phone_name(manufacturer: &str, model: &str) -> String {
    let (brand, model) = (tidy_brand(manufacturer), model.trim());
    // Some phones repeat their brand in their model.
    let name = if model.to_lowercase().starts_with(&brand.to_lowercase()) {
        model.to_owned()
    } else {
        format!("{brand} {model}").trim().to_owned()
    };
    if name.is_empty() {
        "Téléphone".to_owned()
    } else {
        name
    }
}

/// "samsung" and "SAMSUNG" give "Samsung", but "LG" stays.
fn tidy_brand(brand: &str) -> String {
    let brand = brand.trim();
    let mut letters = brand.chars();
    let Some(first) = letters.next() else {
        return String::new();
    };
    let rest = letters.as_str();
    let is_shouted = brand.chars().count() > 3 && !brand.chars().any(char::is_lowercase);
    let rest = if is_shouted {
        rest.to_lowercase()
    } else {
        rest.to_owned()
    };
    first.to_uppercase().chain(rest.chars()).collect()
}

/// A phone with a memory card has two storages, which can hold the same paths.
fn with_folders(storages: Vec<Storage>) -> Vec<PhoneStorage> {
    let several = storages.len() > 1;
    let mut taken = HashSet::new();
    let folders = storages.into_iter().map(|storage| {
        let mut folder = RelativePath::default();
        if several {
            let name = storage.info().description.clone();
            let mut number = 2;
            folder = folder.portable_child(&name);
            while !taken.insert(folder.as_str().to_lowercase()) {
                folder = RelativePath::default().portable_child(&numbered_name(&name, number));
                number += 1;
            }
        }
        PhoneStorage { folder, storage }
    });
    folders.collect()
}

#[cfg(test)]
mod tests;
