//! These tests use the virtual phone of `mtp-rs`: the real protocol, but the
//! files are those of a temporary folder. No real phone is ever opened.

use std::sync::atomic::{AtomicU32, Ordering};

use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, force_operation_wedge};

use super::*;
use crate::test_support::TestFolder;

struct VirtualPhone {
    serial: String,
    phone: Phone,
}

fn open(storages: &[(&str, &TestFolder)]) -> VirtualPhone {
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
    let phone = Phone::open_with(MtpDevice::builder().open_virtual(config)).unwrap();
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
    let runtime = Builder::new_current_thread().enable_time().build().unwrap();
    let silence = std::future::pending::<Result<(), mtp_rs::Error>>();
    let failure = answer(&runtime, Duration::from_millis(10), silence).unwrap_err();
    assert!(failure.is_final());
}

#[test]
fn phones_have_a_readable_name() {
    assert_eq!(phone_name("samsung", "SM-S911B"), "Samsung SM-S911B");
    assert_eq!(phone_name("Xiaomi", "Xiaomi 14"), "Xiaomi 14");
    assert_eq!(phone_name("", " "), "Téléphone");
}
