//! These record a screen that is made up with the real `ffmpeg`, and look at the file with
//! `ffprobe`. Without them on the path they say so and pass: the machine of the user has
//! them, a bare one may not.

use std::fs;
use std::process::Command;
use std::time::{Duration, Instant};

use sysdeck_capture::XRGB8888;

mod paused;
mod says_why;
mod stuck;

use super::*;
use crate::frames::Crop;
use crate::quality::Quality;
use crate::sound::Sound;

/// A folder of the test that goes away with it.
struct Folder(
    PathBuf,
    /// Removes the folder, which is new and has a name nobody can guess, when it is dropped.
    #[allow(dead_code)]
    sysdeck_testutil::TempDir,
);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = sysdeck_testutil::TempDir::new(name);
        Self(dir.path().to_owned(), dir)
    }
}

fn spec(width: u32, height: u32) -> Spec {
    Spec {
        width,
        height,
        format: XRGB8888,
        stride: width * 4,
    }
}

/// A screen that changes about twenty-five times a second.
fn gradient(spec: Spec) -> Source {
    Box::new(move |feeding: Feeding| {
        let _ = feeding.spec.send(Ok(spec));
        let mut shade = 0u8;
        while !feeding.stop.load(Ordering::Relaxed) {
            shade = shade.wrapping_add(5);
            *feeding.slot.lock().unwrap() = Some(Picture {
                width: spec.width,
                height: spec.height,
                format: spec.format,
                stride: spec.stride,
                pixels: vec![shade; (spec.stride * spec.height) as usize],
            });
            thread::sleep(Duration::from_millis(40));
        }
    })
}

fn is_there(program: &str) -> bool {
    Command::new(program)
        .arg("-version")
        .output()
        .is_ok_and(|out| out.status.success())
}

fn after(seconds: f64) -> impl Fn() -> bool {
    let started = Instant::now();
    move || started.elapsed().as_secs_f64() >= seconds
}

/// What `ffprobe` says of the first video stream: codec, width, height and seconds.
fn probe(file: &Path) -> Option<(String, u32, u32, f64)> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries"])
        .arg("stream=codec_name,width,height:format=duration")
        .args(["-of", "default=noprint_wrappers=1"])
        .arg(file)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let value = |key: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
            .map(str::to_owned)
    };
    Some((
        value("codec_name")?,
        value("width")?.parse().ok()?,
        value("height")?.parse().ok()?,
        value("duration")?.parse().ok()?,
    ))
}

fn settings<'a>(folder: &'a Path, stop: &'a dyn Fn() -> bool) -> Settings<'a> {
    Settings {
        encoder: OsString::from("ffmpeg"),
        folder,
        sound: Sound::Nothing,
        quality: Quality::default(),
        crop: None,
        finish_wait: Duration::from_secs(5),
        stall_wait: Duration::from_secs(5),
        stop_asked: stop,
        paused: &|| false,
    }
}

#[test]
fn a_screen_that_changes_becomes_a_video_of_the_size_and_length_it_had() {
    if !is_there("ffmpeg") || !is_there("ffprobe") {
        return eprintln!("no ffmpeg here: not tried");
    }
    let folder = Folder::new("video");
    let stop = after(2.0);
    let file = record(
        gradient(spec(64, 32)),
        &settings(&folder.0, &stop),
        &ZonedDateTime::now(),
    )
    .unwrap();
    assert_eq!(file.parent(), Some(folder.0.as_path()));
    let (codec, width, height, seconds) = probe(&file).expect("a video");
    assert_eq!(codec, "h264");
    assert_eq!((width, height), (64, 32));
    assert!((1.0..=4.0).contains(&seconds), "{seconds} seconds");
}

#[test]
fn a_size_that_is_odd_is_made_even_so_the_encoder_takes_it() {
    if !is_there("ffmpeg") || !is_there("ffprobe") {
        return eprintln!("no ffmpeg here: not tried");
    }
    let folder = Folder::new("odd");
    let stop = after(1.0);
    let file = record(
        gradient(spec(63, 31)),
        &settings(&folder.0, &stop),
        &ZonedDateTime::now(),
    )
    .unwrap();
    let (_, width, height, _) = probe(&file).expect("a video");
    assert_eq!((width, height), (62, 30));
}

#[test]
fn it_never_writes_over_a_file_that_is_there() {
    if !is_there("ffmpeg") {
        return eprintln!("no ffmpeg here: not tried");
    }
    let folder = Folder::new("over");
    let now = ZonedDateTime::now();
    let taken = folder.0.join(file_name(&now));
    fs::write(&taken, b"mine").unwrap();
    let stop = after(0.5);
    let result = record(gradient(spec(64, 32)), &settings(&folder.0, &stop), &now);
    assert_eq!(
        result.unwrap_err().to_string(),
        "the file to record to is already there"
    );
    assert_eq!(fs::read(&taken).unwrap(), b"mine");
}

#[test]
fn an_encoder_that_is_not_there_or_dies_is_an_error_and_not_a_hang() {
    let folder = Folder::new("dead");
    let never = || false;
    for encoder in ["sysdeck-no-such-encoder", "false"] {
        let mut settings = settings(&folder.0, &never);
        settings.encoder = OsString::from(encoder);
        let started = Instant::now();
        let result = record(gradient(spec(64, 32)), &settings, &ZonedDateTime::now());
        assert!(result.is_err(), "{encoder}");
        assert!(started.elapsed() < Duration::from_secs(10), "{encoder}");
    }
}

#[test]
fn a_screen_that_cannot_be_followed_is_an_error() {
    let folder = Folder::new("none");
    let never = || false;
    let broken: Source = Box::new(|feeding: Feeding| {
        let _ = feeding.spec.send(Err("no such screen".to_owned()));
    });
    let result = record(broken, &settings(&folder.0, &never), &ZonedDateTime::now());
    assert_eq!(result.unwrap_err().to_string(), "no such screen");
}

#[test]
fn pictures_in_a_format_with_no_name_are_refused() {
    let folder = Folder::new("format");
    let never = || false;
    let strange = Spec {
        format: 0x1234,
        ..spec(64, 32)
    };
    let result = record(
        gradient(strange),
        &settings(&folder.0, &never),
        &ZonedDateTime::now(),
    );
    assert!(result.is_err());
}

#[test]
fn a_screen_that_ends_ends_the_recording_and_what_was_recorded_is_kept() {
    if !is_there("ffmpeg") || !is_there("ffprobe") {
        return eprintln!("no ffmpeg here: not tried");
    }
    let folder = Folder::new("ends");
    let never = || false;
    let short: Source = Box::new(|feeding: Feeding| {
        let _ = feeding.spec.send(Ok(spec(64, 32)));
        for shade in [10u8, 90, 170] {
            let picture = Picture {
                width: 64,
                height: 32,
                format: XRGB8888,
                stride: 256,
                pixels: vec![shade; 256 * 32],
            };
            *feeding.slot.lock().unwrap() = Some(picture);
            thread::sleep(Duration::from_millis(300));
        }
        // The screen changed its size, or the compositor stopped it.
        feeding.stop.store(true, Ordering::Relaxed);
    });
    let file = record(short, &settings(&folder.0, &never), &ZonedDateTime::now()).unwrap();
    let (_, width, height, seconds) = probe(&file).expect("a video");
    assert_eq!((width, height), (64, 32));
    assert!(seconds > 0.3, "{seconds} seconds");
}

fn crop(x: u32, y: u32, width: u32, height: u32) -> Crop {
    Crop {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn a_part_of_the_screen_is_a_video_of_the_size_of_the_part() {
    if !is_there("ffmpeg") || !is_there("ffprobe") {
        return eprintln!("no ffmpeg here: not tried");
    }
    let folder = Folder::new("part");
    let stop = after(1.0);
    let mut settings = settings(&folder.0, &stop);
    settings.crop = Some(crop(16, 8, 32, 16));
    let file = record(gradient(spec(64, 32)), &settings, &ZonedDateTime::now()).unwrap();
    let (codec, width, height, _) = probe(&file).expect("a video");
    assert_eq!((codec.as_str(), width, height), ("h264", 32, 16));
}

#[test]
fn a_part_outside_the_screen_is_an_error_and_records_nothing() {
    let folder = Folder::new("outside");
    let never = || false;
    for outside in [crop(40, 0, 32, 16), crop(0, 20, 16, 16), crop(0, 0, 0, 5)] {
        let mut settings = settings(&folder.0, &never);
        settings.crop = Some(outside);
        let result = record(gradient(spec(64, 32)), &settings, &ZonedDateTime::now());
        assert!(result.is_err(), "{outside:?}");
    }
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
}

/// An encoder made up: a program that does what `body` says with what it is sent.
fn encoder(folder: &Folder, body: &str) -> OsString {
    use std::os::unix::fs::PermissionsExt;
    let path = folder.0.join("encoder");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path.into_os_string()
}

#[test]
fn the_pictures_are_sent_at_the_rate_of_the_video() {
    let folder = Folder::new("rate");
    let stop = after(2.0);
    let mut settings = settings(&folder.0, &stop);
    // What it is sent is kept as it comes, with nothing encoded.
    settings.encoder = encoder(&folder, r#"cat > "$(dirname "$0")/sink""#);
    record(gradient(spec(64, 32)), &settings, &ZonedDateTime::now()).unwrap();
    let sent = fs::metadata(folder.0.join("sink")).unwrap().len();
    let pictures = sent / (64 * 32 * 4);
    // Thirty a second for two seconds, less what it took for the first to come.
    assert!((45..=65).contains(&pictures), "{pictures} pictures");
}

#[test]
fn an_encoder_that_ends_badly_after_reading_everything_is_an_error() {
    let folder = Folder::new("bad");
    let stop = after(0.5);
    let mut settings = settings(&folder.0, &stop);
    settings.encoder = encoder(&folder, "cat > /dev/null\nexit 3");
    let result = record(gradient(spec(64, 32)), &settings, &ZonedDateTime::now());
    assert_eq!(result.unwrap_err().to_string(), "the encoder failed");
}

#[test]
fn an_encoder_that_ends_well_is_a_file_that_is_there() {
    let folder = Folder::new("good");
    let stop = after(0.5);
    let mut settings = settings(&folder.0, &stop);
    settings.encoder = encoder(&folder, "cat > /dev/null");
    let file = record(gradient(spec(64, 32)), &settings, &ZonedDateTime::now()).unwrap();
    assert_eq!(file.parent(), Some(folder.0.as_path()));
    assert!(file.to_string_lossy().ends_with(".mp4"));
}

#[test]
fn an_encoder_that_does_not_finish_is_ended_after_the_time_it_was_given() {
    let folder = Folder::new("hung");
    let stop = after(0.5);
    let mut settings = settings(&folder.0, &stop);
    settings.finish_wait = Duration::from_millis(800);
    settings.encoder = encoder(&folder, "cat > /dev/null\nexec sleep 60");
    let started = Instant::now();
    let result = record(gradient(spec(64, 32)), &settings, &ZonedDateTime::now());
    assert_eq!(
        result.unwrap_err().to_string(),
        "the encoder did not finish"
    );
    // It was waited for, and not for much longer.
    assert!(started.elapsed() > Duration::from_millis(800));
    assert!(started.elapsed() < Duration::from_secs(8));
}

fn screen_named(name: &str) -> sysdeck_capture::Screen {
    sysdeck_capture::Screen {
        name: name.to_owned(),
        position: (0, 0),
        size: (1, 1),
    }
}

#[test]
fn the_screen_that_was_named_is_the_one_and_otherwise_the_first() {
    let screens = [
        screen_named("DP-1"),
        screen_named("HDMI-A-1"),
        screen_named("eDP-1"),
    ];
    assert_eq!(pick_screen(&screens, Some("eDP-1")), 2);
    assert_eq!(pick_screen(&screens, Some("HDMI-A-1")), 1);
    assert_eq!(pick_screen(&screens, Some("DP-1")), 0);
    assert_eq!(pick_screen(&screens, Some("nowhere")), 0);
    assert_eq!(pick_screen(&screens, None), 0);
    assert_eq!(pick_screen(&[], Some("DP-1")), 0);
}

#[test]
fn a_screen_that_changes_its_size_goes_on_in_the_size_the_video_has() {
    if !is_there("ffmpeg") || !is_there("ffprobe") {
        return eprintln!("no ffmpeg here: not tried");
    }
    let folder = Folder::new("resized");
    let never = || false;
    let changing: Source = Box::new(|feeding: Feeding| {
        let _ = feeding.spec.send(Ok(spec(64, 32)));
        for (width, height) in [(64u32, 32u32), (48, 40), (80, 20)] {
            let picture = Picture {
                width,
                height,
                format: XRGB8888,
                stride: width * 4,
                pixels: vec![120; (width * 4 * height) as usize],
            };
            *feeding.slot.lock().unwrap() = Some(picture);
            thread::sleep(Duration::from_millis(400));
        }
        feeding.stop.store(true, Ordering::Relaxed);
    });
    let file = record(
        changing,
        &settings(&folder.0, &never),
        &ZonedDateTime::now(),
    )
    .unwrap();
    let (_, width, height, seconds) = probe(&file).expect("a video");
    assert_eq!((width, height), (64, 32));
    assert!(seconds > 0.8, "{seconds} seconds");
}

#[test]
fn a_recording_that_is_paused_leaves_out_the_pause_and_is_one_video() {
    if !is_there("ffmpeg") || !is_there("ffprobe") {
        return eprintln!("no ffmpeg here: not tried");
    }
    let folder = Folder::new("paused");
    let started = Instant::now();
    // Recording for the first second, paused for two, recording again for a second more.
    let stop = move || started.elapsed().as_secs_f64() >= 4.2;
    let paused = move || (1.0..3.2).contains(&started.elapsed().as_secs_f64());
    let settings = Settings {
        paused: &paused,
        ..settings(&folder.0, &stop)
    };
    let file = record(gradient(spec(64, 32)), &settings, &ZonedDateTime::now()).unwrap();
    let (_, width, height, seconds) = probe(&file).expect("a video");
    assert_eq!((width, height), (64, 32));
    // About two seconds of recording in four of waiting: not the time of the pause.
    assert!((1.3..3.0).contains(&seconds), "{seconds} seconds");
    let left: Vec<_> = fs::read_dir(&folder.0).unwrap().collect();
    assert_eq!(left.len(), 1, "{left:?}");
}

#[test]
fn a_recording_stopped_while_it_is_paused_keeps_what_was_recorded() {
    if !is_there("ffmpeg") || !is_there("ffprobe") {
        return eprintln!("no ffmpeg here: not tried");
    }
    let folder = Folder::new("stopped-paused");
    let started = Instant::now();
    let stop = move || started.elapsed().as_secs_f64() >= 2.5;
    let paused = move || started.elapsed().as_secs_f64() >= 1.0;
    let settings = Settings {
        paused: &paused,
        ..settings(&folder.0, &stop)
    };
    let file = record(gradient(spec(64, 32)), &settings, &ZonedDateTime::now()).unwrap();
    let (_, _, _, seconds) = probe(&file).expect("a video");
    assert!((0.5..1.8).contains(&seconds), "{seconds} seconds");
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
}
