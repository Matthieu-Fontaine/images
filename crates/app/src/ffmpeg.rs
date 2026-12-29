//! Asks FFmpeg what a video contains: its date, its duration, and one image.
//!
//! FFmpeg is a separate program, installed by the user. It only gets the path of
//! the original, which it opens for reading, and answers through a pipe: it is
//! never given the name of a file to write.

use std::env;
use std::ffi::{OsStr, OsString};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use photo_core::display_path::display_path;
use photo_core::recorded_date::RecordedDate;
use serde::Deserialize;

/// Used if `PHOTO_FFMPEG_DIR` is not set, and relative to the current folder,
/// like the data of the application.
const DEFAULT_DIR: &str = ".local/ffmpeg";

/// A damaged video can keep FFmpeg busy for ever. Generous, because a sleeping
/// disk takes several seconds to answer.
const TIME_LIMIT: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// More than any image of the size asked for.
const MAX_ANSWER_BYTES: u64 = 64 * 1024 * 1024;

/// Videos often start with a black or shaky image.
const MAX_IMAGE_TIME_MS: i64 = 3_000;

/// Old cameras record pixels that are not square: the first `scale` widens the
/// image, the second limits its size, the thumbnail being made from it later.
const IMAGE_FILTER: &str = r"scale=trunc(iw*sar/2)*2:ih,setsar=1,scale=min(960\,iw):-2";

/// What a video says about itself.
#[derive(Debug, Default)]
pub struct VideoContent {
    pub recorded: Option<RecordedDate>,
    pub duration_ms: Option<i64>,
    /// PNG file content. `None` if no image could be extracted.
    pub image: Option<Vec<u8>>,
}

#[derive(Debug, thiserror::Error)]
pub enum VideoReaderError {
    #[error("lecture interrompue")]
    Stopped,
    /// The program itself has a problem, not the video.
    #[error("FFmpeg ne démarre pas ({0})")]
    NotStarted(io::Error),
}

/// What the scan needs. Tests replace FFmpeg, which is not installed everywhere.
pub trait VideoReader {
    /// A video that cannot be read is not an error: nothing is known about it.
    fn read(&self, video: &Path, stop: &AtomicBool) -> Result<VideoContent, VideoReaderError>;
}

pub struct Ffmpeg {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
}

impl Ffmpeg {
    /// Looks in the folder of the application, then where the system looks for
    /// programs. `None` if FFmpeg is not installed.
    pub fn find() -> Option<Self> {
        let own = env::var_os("PHOTO_FFMPEG_DIR").map_or_else(|| DEFAULT_DIR.into(), PathBuf::from);
        // The archive for Windows keeps the programs in a "bin" folder.
        let own = [own.join("bin"), own];
        let system = env::var_os("PATH").unwrap_or_default();
        // A relative folder would depend on where the application was started.
        let system = env::split_paths(&system).filter(|folder| folder.is_absolute());
        own.into_iter()
            .chain(system)
            .find_map(|folder| Self::inside(&folder))
    }

    fn inside(folder: &Path) -> Option<Self> {
        let program = |name: &str| {
            let path = folder.join(format!("{name}{}", env::consts::EXE_SUFFIX));
            path.is_file().then_some(path)
        };
        Some(Self {
            ffmpeg: program("ffmpeg")?,
            ffprobe: program("ffprobe")?,
        })
    }

    /// Date and duration.
    fn describe(&self, address: &OsStr, stop: &AtomicBool) -> Result<Description, Failure> {
        let mut command = Command::new(&self.ffprobe);
        command
            .args(["-v", "error", "-protocol_whitelist", "file"])
            .args(["-show_entries", "format=duration:format_tags"])
            .args(["-of", "json", "-i"])
            .arg(address);
        let answer = run(command, stop)?;
        serde_json::from_slice(&answer).map_err(|_| Failure::Unreadable)
    }

    /// The image shown at this moment.
    fn image(&self, address: &OsStr, time_ms: i64, stop: &AtomicBool) -> Result<Vec<u8>, Failure> {
        let mut command = Command::new(&self.ffmpeg);
        command
            .args(["-nostdin", "-v", "error", "-protocol_whitelist", "file"])
            // Before "-i": jumps to this moment instead of decoding until then.
            .args(["-ss", &format!("{time_ms}ms"), "-i"])
            .arg(address)
            // Capital V: a real video track, not the cover of an album.
            .args(["-map", "0:V:0", "-frames:v", "1", "-vf", IMAGE_FILTER])
            .args(["-c:v", "png", "-pix_fmt", "rgb24", "-f", "image2pipe"])
            .arg("pipe:1");
        let image = run(command, stop)?;
        // FFmpeg does not consider this as a failure.
        if image.is_empty() {
            return Err(Failure::Unreadable);
        }
        Ok(image)
    }
}

impl VideoReader for Ffmpeg {
    fn read(&self, video: &Path, stop: &AtomicBool) -> Result<VideoContent, VideoReaderError> {
        let address = address(video);
        let Some(description) = readable(self.describe(&address, stop))? else {
            return Ok(VideoContent::default());
        };
        let duration_ms = description.duration_ms();
        let time = duration_ms.map_or(0, |duration| (duration / 10).min(MAX_IMAGE_TIME_MS));
        let mut image = readable(self.image(&address, time, stop))?;
        // The announced duration can be wrong, or this moment damaged.
        if image.is_none() && time > 0 {
            image = readable(self.image(&address, 0, stop))?;
        }
        Ok(VideoContent {
            recorded: description.recorded(),
            duration_ms,
            image,
        })
    }
}

/// With "file:", a name that looks like an option or an Internet address is still
/// a file. The form of Windows paths that starts with `\\?\` is not understood by
/// every version of FFmpeg.
fn address(video: &Path) -> OsString {
    let mut address = OsString::from("file:");
    match video.to_str() {
        Some(path) => address.push(display_path(path)),
        None => address.push(video),
    }
    address
}

enum Failure {
    Unreadable,
    Reader(VideoReaderError),
}

/// Separates what concerns the video from what must end the search.
fn readable<T>(result: Result<T, Failure>) -> Result<Option<T>, VideoReaderError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(Failure::Unreadable) => Ok(None),
        Err(Failure::Reader(error)) => Err(error),
    }
}

/// Runs a program and returns what it writes. It is stopped if it takes too long,
/// or if the user stops the scan.
fn run(mut command: Command, stop: &AtomicBool) -> Result<Vec<u8>, Failure> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| Failure::Reader(VideoReaderError::NotStarted(error)))?;
    let output = child.stdout.take();
    // In another thread: a program whose answer is not read as it comes waits for
    // ever, and reading here would prevent watching the clock.
    let reader = thread::spawn(move || {
        let mut answer = Vec::new();
        output
            .map_or(Ok(0), |output| {
                output.take(MAX_ANSWER_BYTES).read_to_end(&mut answer)
            })
            .map(|_| answer)
    });
    let ended = wait(&mut child, stop);
    // The end of the program closes the pipe, so this does not wait.
    let answer = reader.join();
    match (ended?, answer) {
        (true, Ok(Ok(answer))) => Ok(answer),
        _ => Err(Failure::Unreadable),
    }
}

/// Whether the program succeeded. It has ended in every case.
fn wait(child: &mut Child, stop: &AtomicBool) -> Result<bool, Failure> {
    let start = Instant::now();
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Ok(status.success());
        }
        let stopped = stop.load(Ordering::Relaxed);
        if stopped || start.elapsed() > TIME_LIMIT {
            // An error means that it has just ended by itself.
            let _ = child.kill();
            let _ = child.wait();
            return if stopped {
                Err(Failure::Reader(VideoReaderError::Stopped))
            } else {
                Ok(false)
            };
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Answer of ffprobe. Everything in it is optional.
#[derive(Debug, Default, Deserialize)]
struct Description {
    #[serde(default)]
    format: Format,
}

#[derive(Debug, Default, Deserialize)]
struct Format {
    /// In seconds, as a text.
    duration: Option<String>,
    #[serde(default)]
    tags: Tags,
}

#[derive(Debug, Default, Deserialize)]
struct Tags {
    creation_time: Option<String>,
    /// Written by iPhones, with their time zone: better than the other one.
    #[serde(rename = "com.apple.quicktime.creationdate")]
    apple_date: Option<String>,
}

impl Description {
    fn duration_ms(&self) -> Option<i64> {
        let seconds: f64 = self.format.duration.as_ref()?.parse().ok()?;
        // Also refuses what is not a number. "as" cannot overflow here.
        (0.0..1e9)
            .contains(&seconds)
            .then(|| (seconds * 1000.0).round() as i64)
    }

    fn recorded(&self) -> Option<RecordedDate> {
        let tags = &self.format.tags;
        [&tags.apple_date, &tags.creation_time]
            .into_iter()
            .flatten()
            .find_map(|date| RecordedDate::parse(date))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestFolder;

    fn description(json: &str) -> Description {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn the_date_with_a_time_zone_is_preferred() {
        let phone = description(
            r#"{"format": {"duration": "12.3456", "tags": {
                "major_brand": "qt  ",
                "creation_time": "2021-07-14T08:30:00.000000Z",
                "com.apple.quicktime.creationdate": "2021-07-14T10:30:00+0200"}}}"#,
        );
        assert_eq!(phone.duration_ms(), Some(12_346));
        assert_eq!(
            phone.recorded(),
            RecordedDate::parse("2021-07-14T10:30:00+0200")
        );
    }

    #[test]
    fn missing_or_absurd_values_are_unknown() {
        for json in [
            "{}",
            r#"{"format": {}}"#,
            r#"{"format": {"duration": "N/A", "tags": {"creation_time": "1904-01-01T00:00:00Z"}}}"#,
            r#"{"format": {"duration": "-1"}}"#,
            r#"{"format": {"duration": "nan"}}"#,
        ] {
            let description = description(json);
            assert_eq!(description.duration_ms(), None, "{json}");
            assert_eq!(description.recorded(), None, "{json}");
        }
    }

    #[test]
    fn both_programs_are_needed() {
        let folder = TestFolder::new();
        let program = |name| format!("{name}{}", env::consts::EXE_SUFFIX);
        folder.write(&program("ffmpeg"), b"");
        assert!(Ffmpeg::inside(folder.path()).is_none());
        folder.write(&program("ffprobe"), b"");
        assert!(Ffmpeg::inside(folder.path()).is_some());
    }

    /// Makes a video with FFmpeg itself, then reads it.
    #[test]
    #[ignore = "needs FFmpeg: cargo test -- --ignored"]
    fn reads_a_real_video_without_changing_it() {
        let ffmpeg = Ffmpeg::find().expect("FFmpeg is not installed");
        let folder = TestFolder::new();
        folder.write("Été 100% - 'a' & b/file.txt", b"");
        // As the application does; on Windows, the path starts with \\?\.
        let root = folder.path().canonicalize().unwrap();
        let video = root.join("Été 100% - 'a' & b").join("-vidéo.mp4");
        let made = Command::new(&ffmpeg.ffmpeg)
            .args(["-v", "error", "-f", "lavfi", "-i"])
            // Pixels twice as wide as high, as in some old videos.
            .arg("color=red:size=160x240:duration=2,setsar=2")
            .args(["-metadata", "creation_time=2021-07-14T08:30:00Z"])
            .arg(address(&video))
            .status()
            .unwrap();
        assert!(made.success());
        folder.write("broken.mp4", b"not a video");
        let before = folder.snapshot();

        let running = AtomicBool::new(false);
        let content = ffmpeg.read(&video, &running).unwrap();
        assert_eq!(content.duration_ms, Some(2_000));
        assert_eq!(
            content.recorded,
            RecordedDate::parse("2021-07-14T08:30:00Z")
        );
        let image = image::load_from_memory(&content.image.unwrap())
            .unwrap()
            .into_rgb8();
        assert_eq!(image.dimensions(), (320, 240));
        assert!(image.get_pixel(100, 100)[0] > 200);

        let broken = ffmpeg.read(&root.join("broken.mp4"), &running).unwrap();
        assert!(broken.image.is_none() && broken.duration_ms.is_none());

        let stopped = ffmpeg.read(&video, &AtomicBool::new(true));
        assert!(matches!(stopped, Err(VideoReaderError::Stopped)));
        assert_eq!(folder.snapshot(), before);
    }
}
