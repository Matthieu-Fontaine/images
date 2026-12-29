//! These tests use the virtual phone of `mtp-rs`: the real protocol, but the
//! files are those of a temporary folder. No real phone is ever opened.

use std::sync::atomic::AtomicU32;

use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, force_operation_wedge};

use super::*;
use crate::test_support::TestFolder;

struct VirtualPhone {
    serial: String,
    phone: Phone,
}

fn never() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

fn open(storages: &[(&str, &TestFolder)]) -> VirtualPhone {
    open_remembering(storages, None)
}

fn open_remembering(storages: &[(&str, &TestFolder)], memory: Option<Memory>) -> VirtualPhone {
    // The library finds its virtual phones by serial, across all the tests.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let serial = format!("test-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let storages = storages.iter().map(|(name, folder)| VirtualStorageConfig {
        description: (*name).to_owned(),
        capacity: 1 << 40,
        backing_dir: folder.path().to_owned(),
        // A forbidden write would also be refused by the phone.
        read_only: true,
    });
    let config = VirtualDeviceConfig {
        manufacturer: "samsung".to_owned(),
        model: "SM-TEST".to_owned(),
        serial: serial.clone(),
        storages: storages.collect(),
        watch_backing_dirs: false,
        dates_include_offset: true,
        ..Default::default()
    };
    let opening = MtpDevice::builder().open_virtual(config);
    let phone = Phone::open_with(opening, memory, never(), PATIENCE).unwrap();
    VirtualPhone { serial, phone }
}

fn path(text: &str) -> RelativePath {
    RelativePath::new(Path::new(text)).unwrap()
}

/// Paths of the photos and videos, in alphabetical order.
fn media(phone: &Phone) -> Vec<(String, FileStamp)> {
    let mut media: Vec<_> = phone
        .files()
        .filter_map(|found| match found {
            Found::Media { path, stamp, .. } => Some((path.to_string(), stamp)),
            _ => None,
        })
        .collect();
    media.sort_by(|one, other| one.0.cmp(&other.0));
    media
}

fn read(phone: &Phone, path: &RelativePath) -> Result<Vec<u8>, IssueReason> {
    let mut content = Vec::new();
    let end = phone.read_blocks(path, &mut |block| {
        content.extend_from_slice(block);
        ControlFlow::Continue(())
    })?;
    assert!(end.is_continue());
    Ok(content)
}

#[test]
fn a_phone_is_listed_and_read_without_changing_it() {
    let folder = TestFolder::new();
    // Longer than what is asked to the phone at once.
    let video: Vec<u8> = (0..3_000_000_u32)
        .map(|index| (index % 251) as u8)
        .collect();
    folder.write("DCIM/Camera/a.jpg", b"photo");
    folder.write("DCIM/Camera/film.mp4", &video);
    folder.write("Pictures/Été/b.PNG", b"another");
    folder.write("Music/song.mp3", b"music");
    folder.set_modified("DCIM/Camera/a.jpg", 1_700_000_000);
    let before = folder.snapshot();
    let phone = open(&[("Internal storage", &folder)]).phone;

    let listed = media(&phone);
    let paths: Vec<_> = listed.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "DCIM/Camera/a.jpg",
            "DCIM/Camera/film.mp4",
            "Pictures/Été/b.PNG"
        ]
    );
    let expected = FileStamp {
        size: 5,
        modified_ns: 1_700_000_000_000_000_000,
    };
    assert_eq!(listed[0].1, expected);
    let others = phone.files().filter(
        |found| matches!(found, Found::Other { extension: Some(extension) } if extension == "mp3"),
    );
    assert_eq!(others.count(), 1);

    for (file, stamp) in &listed {
        phone.check_unchanged(&path(file), *stamp).unwrap();
    }
    assert_eq!(read(&phone, &path("DCIM/Camera/a.jpg")).unwrap(), b"photo");
    assert_eq!(read(&phone, &path("DCIM/Camera/film.mp4")).unwrap(), video);
    phone.check().unwrap();
    assert_eq!(folder.snapshot(), before);

    assert_eq!(phone.name(), "Samsung SM-TEST");
    let card = phone.card();
    assert_eq!(
        (card.name.as_str(), card.bytes_total),
        ("Samsung SM-TEST", 1 << 40)
    );
    assert!(card.bytes_used < card.bytes_total, "{card:?}");
    let shown = phone.shown_file("DCIM/Camera/a.jpg");
    assert_eq!(shown, "Samsung SM-TEST : DCIM/Camera/a.jpg");
}

#[test]
fn a_memory_card_does_not_mix_with_the_phone() {
    let (inside, card) = (TestFolder::new(), TestFolder::new());
    inside.write("DCIM/a.jpg", b"inside");
    card.write("DCIM/a.jpg", b"on the card");
    let phone = open(&[("Phone", &inside), ("Card", &card)]).phone;
    let paths: Vec<_> = media(&phone).into_iter().map(|(path, _)| path).collect();
    assert_eq!(paths, ["Card/DCIM/a.jpg", "Phone/DCIM/a.jpg"]);
    let content = read(&phone, &path("Card/DCIM/a.jpg")).unwrap();
    assert_eq!(content, b"on the card");
}

#[test]
fn a_photo_changed_or_removed_since_the_listing_is_refused() {
    let folder = TestFolder::new();
    folder.write("a.jpg", b"first");
    folder.write("b.jpg", b"second");
    let phone = open(&[("Internal storage", &folder)]).phone;
    let listed = media(&phone);

    folder.write("a.jpg", b"longer than before");
    let changed = phone.check_unchanged(&path("a.jpg"), listed[0].1);
    assert!(matches!(changed, Err(IssueReason::ChangedSinceScan)));
    let mixed = read(&phone, &path("a.jpg"));
    assert!(matches!(mixed, Err(IssueReason::ChangedWhileReading)));

    folder.rename("b.jpg", "away.jpg");
    assert!(phone.check_unchanged(&path("b.jpg"), listed[1].1).is_err());
    // Never listed.
    assert!(read(&phone, &path("c.jpg")).is_err());
}

#[test]
fn stopping_in_the_middle_of_a_video_leaves_the_phone_usable() {
    let folder = TestFolder::new();
    folder.write("film.mp4", &vec![7; 3_000_000]);
    let phone = open(&[("Internal storage", &folder)]).phone;
    media(&phone);
    let mut blocks = 0;
    let end = phone.read_blocks(&path("film.mp4"), &mut |_| {
        blocks += 1;
        ControlFlow::Break(())
    });
    assert!(end.unwrap().is_break());
    assert_eq!(blocks, 1);
    assert_eq!(read(&phone, &path("film.mp4")).unwrap().len(), 3_000_000);
}

#[test]
fn a_phone_that_stopped_answering_is_not_asked_again() {
    let folder = TestFolder::new();
    folder.write("DCIM/a.jpg", b"photo");
    folder.write("Pictures/b.jpg", b"photo");
    let VirtualPhone { serial, phone } = open(&[("Internal storage", &folder)]);
    media(&phone);

    assert!(force_operation_wedge(&serial));
    let failed = read(&phone, &path("DCIM/a.jpg")).unwrap_err();
    assert_eq!(failed.to_string(), "illisible (il ne répond plus)");
    // The virtual phone would answer again, a real one would make us wait.
    assert!(phone.check().is_err());
    assert!(media(&phone).is_empty());
    let issues = phone
        .files()
        .filter(|found| matches!(found, Found::Issue(_)));
    assert_eq!(issues.count(), 1);
}

#[test]
fn a_silent_phone_is_abandoned() {
    let requests = Requests::new(never()).unwrap();
    let silence = std::future::pending::<Result<(), mtp_rs::Error>>();
    let failure = requests.answer(Duration::from_millis(10), silence);
    assert!(matches!(failure, Err(Failure::Silent)));
}

/// Without waiting for the two minutes a phone is given to answer.
#[test]
fn the_user_can_stop_while_the_phone_does_not_answer() {
    let requests = Requests::new(Arc::new(AtomicBool::new(true))).unwrap();
    let silence = std::future::pending::<Result<(), mtp_rs::Error>>();
    let failure = requests.answer(Duration::from_secs(3_600), silence);
    assert!(matches!(failure, Err(Failure::Stopped)));
    // An answer that is there is still taken.
    let answer = requests.answer(PATIENCE, async { Ok(1) });
    assert!(matches!(answer, Ok(1)));
}

#[test]
fn folders_of_thumbnails_are_not_opened() {
    let folder = TestFolder::new();
    folder.write("Pictures/.thumbnails/1.jpg", b"small");
    folder.write("Pictures/a.jpg", b"photo");
    let phone = open(&[("Internal storage", &folder)]).phone;
    let paths: Vec<_> = media(&phone).into_iter().map(|(path, _)| path).collect();
    assert_eq!(paths, ["Pictures/a.jpg"]);
    let mut folders: Vec<_> = phone
        .files()
        .filter_map(|found| match found {
            Found::Folder(path) => Some(path.to_string()),
            _ => None,
        })
        .collect();
    folders.sort();
    assert_eq!(folders, ["Pictures", "Pictures/.thumbnails"]);
}

/// Gives the next listing something to compare itself with.
#[test]
fn the_number_of_folders_is_remembered_after_a_whole_listing() {
    let (data, folder) = (TestFolder::new(), TestFolder::new());
    folder.write("DCIM/Camera/a.jpg", b"photo");
    folder.write("Pictures/.thumbnails/1.jpg", b"small");
    let memory = Memory::open(data.path(), "one").unwrap();
    let phone = open_remembering(&[("Internal storage", &folder)], Some(memory));
    let VirtualPhone { serial, phone } = phone;
    assert_eq!(phone.expected_folders(), None);

    // Given up in the middle.
    drop(phone.files().next());
    assert_eq!(phone.expected_folders(), None);
    let given = |found: &Found| matches!(found, Found::Folder(_));
    assert_eq!(phone.files().filter(given).count(), 4);
    assert_eq!(phone.expected_folders(), Some(4));

    // A phone that is lost gives nothing, which must not replace it.
    assert!(force_operation_wedge(&serial));
    phone.files().for_each(drop);
    assert_eq!(phone.expected_folders(), Some(4));
}

#[test]
fn what_was_read_is_remembered_for_each_phone_until_it_changes() {
    let data = TestFolder::new();
    let memory = |phone| Memory::open(data.path(), phone).unwrap();
    let (file, hash) = (path("DCIM/a.jpg"), blake3::hash(b"photo"));
    let stamp = |size, modified_ns| FileStamp { size, modified_ns };
    memory("one")
        .remember(&file, stamp(5, 1_000), &hash)
        .unwrap();

    // Opened again, as after a restart.
    assert_eq!(memory("one").hash(&file, stamp(5, 1_000)), Some(hash));
    assert_eq!(memory("other").hash(&file, stamp(5, 1_000)), None);
    assert_eq!(memory("one").hash(&file, stamp(6, 1_000)), None);
    assert_eq!(memory("one").hash(&file, stamp(5, 2_000)), None);
    assert_eq!(
        memory("one").hash(&path("DCIM/b.jpg"), stamp(5, 1_000)),
        None
    );

    let edited = blake3::hash(b"edited");
    memory("one")
        .remember(&file, stamp(6, 2_000), &edited)
        .unwrap();
    assert_eq!(memory("one").hash(&file, stamp(6, 2_000)), Some(edited));
    assert_eq!(memory("one").hash(&file, stamp(5, 1_000)), None);
}

#[test]
fn phones_have_a_readable_name() {
    assert_eq!(phone_name("samsung", "SM-S911B"), "Samsung SM-S911B");
    assert_eq!(phone_name("Xiaomi", "Xiaomi 14"), "Xiaomi 14");
    assert_eq!(phone_name("", " "), "Téléphone");
    // Before it is open, only the USB port speaks for it.
    let name = |brand: Option<&str>| {
        let plugged = Plugged {
            location: 7,
            serial: None,
            brand: brand.map(str::to_owned),
        };
        assert_eq!(plugged.id(), "port-7");
        plugged.name()
    };
    assert_eq!(name(Some("SAMSUNG")), "Téléphone Samsung");
    assert_eq!(name(Some("LG")), "Téléphone LG");
    assert_eq!(name(None), "Téléphone");
}
