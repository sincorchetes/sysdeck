use super::*;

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
