//! An encoder that takes no more pictures must neither hang the recorder nor hide the stop.

use super::*;

/// An encoder that never reads what it is sent, as `ffmpeg` did once, holding what it had.
fn deaf(folder: &Folder) -> OsString {
    encoder(folder, "exec sleep 60")
}

#[test]
fn a_stop_is_heard_while_the_encoder_takes_no_pictures() {
    let folder = Folder::new("deaf-stop");
    let stop = after(1.0);
    let mut settings = settings(&folder.0, &stop);
    settings.finish_wait = Duration::from_millis(800);
    settings.stall_wait = Duration::from_secs(60);
    settings.encoder = deaf(&folder);
    let started = Instant::now();
    let result = record(gradient(spec(640, 360)), &settings, &ZonedDateTime::now());
    assert_eq!(
        result.unwrap_err().to_string(),
        "the encoder did not finish"
    );
    assert!(
        started.elapsed() < Duration::from_secs(8),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn an_encoder_that_takes_no_pictures_for_a_while_is_given_up_without_a_stop() {
    let folder = Folder::new("deaf-stall");
    let never = || false;
    let mut settings = settings(&folder.0, &never);
    settings.stall_wait = Duration::from_secs(1);
    settings.encoder = deaf(&folder);
    let started = Instant::now();
    let result = record(gradient(spec(640, 360)), &settings, &ZonedDateTime::now());
    assert_eq!(
        result.unwrap_err().to_string(),
        "the encoder stopped taking pictures"
    );
    // It is ended at once and not waited for as long as one that is just slow to close the file.
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );
}
