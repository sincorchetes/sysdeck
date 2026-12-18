//! Pausing and stopping, in every order. The encoder here is made up and, like `ffmpeg` with
//! sound, never finishes when it was given no picture: a piece must never be started empty.

use super::*;

/// Closes the file it is told to write once it has pictures, and hangs without any.
fn picky(folder: &Folder) -> OsString {
    encoder(
        folder,
        r#"for last; do :; done
case "$*" in *concat*) : > "$last"; exit 0;; esac
[ "$(cat | wc -c)" -eq 0 ] && exec sleep 60
: > "$last""#,
    )
}

fn settings_for<'a>(
    folder: &'a Folder,
    stop: &'a dyn Fn() -> bool,
    paused: &'a dyn Fn() -> bool,
) -> Settings<'a> {
    Settings {
        encoder: picky(folder),
        finish_wait: Duration::from_secs(2),
        paused,
        ..settings(&folder.0, stop)
    }
}

fn between(started: Instant, from: f64, to: f64) -> bool {
    (from..to).contains(&started.elapsed().as_secs_f64())
}

fn videos(folder: &Folder) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(&folder.0)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".mp4"))
        .collect();
    names.sort();
    names
}

/// Records with the stop and the pauses that `plan` says, and checks that one video is saved.
fn saved_in_time(name: &str, stop_at: f64, pauses: &[(f64, f64)], most: f64) {
    let folder = Folder::new(name);
    let started = Instant::now();
    let stop = move || started.elapsed().as_secs_f64() >= stop_at;
    let paused = move || pauses.iter().any(|(from, to)| between(started, *from, *to));
    let settings = settings_for(&folder, &stop, &paused);
    let file = record(gradient(spec(64, 32)), &settings, &ZonedDateTime::now()).unwrap();
    assert!(
        started.elapsed().as_secs_f64() < most,
        "{:?}",
        started.elapsed()
    );
    assert_eq!(
        videos(&folder),
        [file.file_name().unwrap().to_string_lossy()]
    );
}

#[test]
fn a_recording_paused_as_it_starts_does_not_start_an_encoder_with_nothing() {
    saved_in_time("paused-start", 3.0, &[(0.0, 1.0)], 6.0);
}

#[test]
fn going_on_and_stopping_at_once_is_saved() {
    saved_in_time("resume-stop", 2.0, &[(1.0, 2.0)], 5.0);
}

#[test]
fn stopping_while_paused_ends_at_once_and_is_saved() {
    saved_in_time("stop-paused", 1.6, &[(0.8, 60.0)], 3.5);
}

#[test]
fn pausing_twice_is_one_video() {
    saved_in_time("twice", 3.0, &[(0.8, 1.2), (1.6, 2.0)], 6.0);
}

#[test]
fn pausing_and_stopping_at_the_same_moment_is_saved() {
    saved_in_time("both", 1.0, &[(1.0, 60.0)], 4.0);
}

#[test]
fn a_pause_that_is_quickly_over_is_still_one_video() {
    saved_in_time("blink", 2.0, &[(0.8, 0.85), (1.0, 1.05)], 5.0);
}

#[test]
fn stopping_before_anything_was_seen_says_nothing_was_recorded_at_once() {
    let folder = Folder::new("blind");
    let stop = after(0.5);
    let paused = || false;
    let settings = settings_for(&folder, &stop, &paused);
    let blind: Source = Box::new(|feeding: Feeding| {
        let _ = feeding.spec.send(Ok(spec(64, 32)));
        while !feeding.stop.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(20));
        }
    });
    let started = Instant::now();
    let result = record(blind, &settings, &ZonedDateTime::now());
    assert_eq!(result.unwrap_err().to_string(), "nothing was recorded");
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(videos(&folder).is_empty());
}
