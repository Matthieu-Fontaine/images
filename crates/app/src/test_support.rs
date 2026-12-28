//! Temporary folders for tests. Tests never touch the real collection.
#![expect(
    clippy::disallowed_methods,
    reason = "tests build and alter their own temporary files"
)]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use exif::experimental::Writer;
use exif::{Field, In, Rational, Tag, Value};
use image::codecs::jpeg::JpegEncoder;
use image::{ImageEncoder, Rgb, RgbImage, Rgba, RgbaImage};
use tempfile::TempDir;

/// Builds JPEG photos, red on the left half and blue on the right.
pub struct TestPhoto {
    image: RgbImage,
    exif_fields: Vec<Field>,
    icc_profile: Option<Vec<u8>>,
}

impl TestPhoto {
    pub fn new(width: u32, height: u32) -> Self {
        let image = RgbImage::from_fn(width, height, |x, _| {
            Rgb(if x < width / 2 {
                [255, 0, 0]
            } else {
                [0, 0, 255]
            })
        });
        Self {
            image,
            exif_fields: Vec::new(),
            icc_profile: None,
        }
    }

    pub fn taken(self, date: &str) -> Self {
        let value = Value::Ascii(vec![date.as_bytes().to_vec()]);
        self.exif_field(Tag::DateTimeOriginal, value)
    }

    pub fn orientation(self, orientation: u16) -> Self {
        self.exif_field(Tag::Orientation, Value::Short(vec![orientation]))
    }

    /// In decimal degrees. (0, 0) is what a device without signal writes.
    pub fn position(self, latitude: f64, longitude: f64) -> Self {
        let angle = |degrees: f64| {
            let seconds = (degrees.abs() * 3600.0).round() as u32;
            let parts = [seconds / 3600, seconds / 60 % 60, seconds % 60];
            Value::Rational(parts.map(|part| Rational::from((part, 1))).to_vec())
        };
        let side = |name: &str| Value::Ascii(vec![name.as_bytes().to_vec()]);
        self.exif_field(
            Tag::GPSLatitudeRef,
            side(if latitude < 0.0 { "S" } else { "N" }),
        )
        .exif_field(Tag::GPSLatitude, angle(latitude))
        .exif_field(
            Tag::GPSLongitudeRef,
            side(if longitude < 0.0 { "W" } else { "E" }),
        )
        .exif_field(Tag::GPSLongitude, angle(longitude))
    }

    pub fn icc_profile(mut self, profile: Vec<u8>) -> Self {
        self.icc_profile = Some(profile);
        self
    }

    fn exif_field(mut self, tag: Tag, value: Value) -> Self {
        self.exif_fields.push(Field {
            tag,
            ifd_num: In::PRIMARY,
            value,
        });
        self
    }

    pub fn jpeg(&self) -> Vec<u8> {
        let mut content = Vec::new();
        let mut encoder = JpegEncoder::new(&mut content);
        if !self.exif_fields.is_empty() {
            encoder.set_exif_metadata(self.exif_block()).unwrap();
        }
        if let Some(profile) = &self.icc_profile {
            encoder.set_icc_profile(profile.clone()).unwrap();
        }
        encoder.encode_image(&self.image).unwrap();
        content
    }

    /// Only the header of a HEIC photo, without pixels: nothing decodes them yet.
    /// A box is its length, its name, then its content.
    pub fn heic(&self) -> Vec<u8> {
        let make_box = |name: &[u8; 4], parts: &[&[u8]]| {
            let content = parts.concat();
            let length = (content.len() as u32 + 8).to_be_bytes();
            [&length, name.as_slice(), &content].concat()
        };
        let file_type = make_box(b"ftyp", &[b"heic", &[0; 4], b"mif1", b"heic"]);
        // The item is the block, after the length of the prefix it starts with.
        let mut item = [&[0, 0, 0, 6], b"Exif\0\0".as_slice()].concat();
        if !self.exif_fields.is_empty() {
            item.extend(self.exif_block());
        }
        let entry = make_box(b"infe", &[&[2, 0, 0, 0], &[0, 1], &[0, 0], b"Exif", b"\0"]);
        let items = make_box(b"iinf", &[&[0; 4], &[0, 1], &entry]);
        let header = |start: u32| {
            let place = [start.to_be_bytes(), (item.len() as u32).to_be_bytes()].concat();
            let one_item = [0x44, 0, 0, 1, 0, 1, 0, 0, 0, 1];
            let location = make_box(b"iloc", &[&[0; 4], &one_item, &place]);
            let meta = make_box(b"meta", &[&[0; 4], &items, &location]);
            [file_type.as_slice(), &meta].concat()
        };
        // The place of the item depends on the length of what comes before it.
        let start = header(0).len() as u32 + 8;
        [header(start), make_box(b"mdat", &[&item])].concat()
    }

    fn exif_block(&self) -> Vec<u8> {
        let mut writer = Writer::new();
        for field in &self.exif_fields {
            writer.push_field(field);
        }
        let mut block = io::Cursor::new(Vec::new());
        writer.write(&mut block, false).unwrap();
        block.into_inner()
    }
}

/// A PNG image of a single colour, with transparency.
pub fn png(width: u32, height: u32, colour: [u8; 4]) -> Vec<u8> {
    let mut content = io::Cursor::new(Vec::new());
    RgbaImage::from_pixel(width, height, Rgba(colour))
        .write_to(&mut content, image::ImageFormat::Png)
        .unwrap();
    content.into_inner()
}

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

    pub fn copy(&self, from: &str, to: &str) {
        let content = fs::read(self.path().join(from)).unwrap();
        self.write(to, &content);
    }

    pub fn remove_folder(&self, relative: &str) {
        fs::remove_dir_all(self.path().join(relative)).unwrap();
    }

    pub fn set_modified(&self, relative: &str, seconds_since_1970: u64) {
        let file = fs::File::options()
            .write(true)
            .open(self.path().join(relative))
            .unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds_since_1970))
            .unwrap();
    }

    pub fn set_read_only(&self, relative: &str, read_only: bool) {
        let path = self.path().join(relative);
        let mut permissions = path.metadata().unwrap().permissions();
        permissions.set_readonly(read_only);
        fs::set_permissions(path, permissions).unwrap();
    }

    /// Creates a folder that is only a link to another one.
    pub fn link_folder(&self, relative: &str, target: &Path) {
        let link = self.path().join(relative);
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        // A junction: unlike a symbolic link, it needs no special right.
        #[cfg(windows)]
        {
            let native = |path: &Path| {
                let path = path.canonicalize().unwrap();
                photo_core::display_path::display_path(path.to_str().unwrap())
            };
            let link = Path::new(&native(link.parent().unwrap())).join(relative);
            let output = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(link)
                .arg(native(target))
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
        }
    }

    /// Opens a file the way a program that forbids moving it does.
    #[cfg(windows)]
    pub fn lock(&self, relative: &str) -> fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        fs::File::options()
            .read(true)
            .share_mode(0)
            .open(self.path().join(relative))
            .unwrap()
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
