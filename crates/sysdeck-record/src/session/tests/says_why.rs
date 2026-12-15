//! An encoder that fails must say why, in the error that becomes the notification.

use super::*;

#[test]
fn what_an_encoder_that_fails_said_is_in_the_error() {
    let folder = Folder::new("says-why");
    let never = || false;
    let mut settings = settings(&folder.0, &never);
    settings.stall_wait = Duration::from_secs(5);
    settings.encoder = encoder(
        &folder,
        "echo 'Unknown encoder libx264' >&2; echo 'Conversion failed' >&2; exit 1",
    );
    let result = record(gradient(spec(640, 360)), &settings, &ZonedDateTime::now());
    let error = result.unwrap_err().to_string();
    assert!(
        error.contains("Unknown encoder libx264 / Conversion failed"),
        "{error}"
    );
}

#[test]
fn an_encoder_that_fails_without_a_word_is_only_said_to_have_failed() {
    let folder = Folder::new("says-nothing");
    let never = || false;
    let mut settings = settings(&folder.0, &never);
    settings.stall_wait = Duration::from_secs(5);
    settings.encoder = encoder(&folder, "cat > /dev/null; exit 1");
    let stop = after(1.0);
    settings.stop_asked = &stop;
    let result = record(gradient(spec(640, 360)), &settings, &ZonedDateTime::now());
    assert_eq!(result.unwrap_err().to_string(), "the encoder failed");
}
