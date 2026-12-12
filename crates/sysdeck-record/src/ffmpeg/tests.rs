use std::path::PathBuf;

use super::*;

fn words(recipe: &Recipe<'_>) -> Vec<String> {
    arguments(recipe)
        .iter()
        .map(|word| word.to_string_lossy().into_owned())
        .collect()
}

fn recipe<'a>(file: &'a Path, sound: bool) -> Recipe<'a> {
    Recipe {
        width: 1920,
        height: 1080,
        pixel: "bgr0",
        sound,
        file,
    }
}

/// The word after `flag`.
fn after<'a>(words: &'a [String], flag: &str) -> Option<&'a str> {
    let at = words.iter().position(|word| word == flag)?;
    words.get(at + 1).map(String::as_str)
}

#[test]
fn the_pictures_are_said_to_be_raw_of_the_size_and_pixels_they_are() {
    let file = PathBuf::from("/home/u/Videos/a.mp4");
    let words = words(&recipe(&file, false));
    assert_eq!(after(&words, "-pixel_format"), Some("bgr0"));
    assert_eq!(after(&words, "-video_size"), Some("1920x1080"));
    assert_eq!(after(&words, "-framerate"), Some("30"));
    assert_eq!(after(&words, "-i"), Some("pipe:0"));
}

#[test]
fn the_file_comes_last_and_is_never_overwritten() {
    let file = PathBuf::from("/home/u/Videos/a.mp4");
    let words = words(&recipe(&file, false));
    assert_eq!(
        words.last().map(String::as_str),
        Some("/home/u/Videos/a.mp4")
    );
    assert!(words.contains(&"-n".to_owned()));
    assert!(!words.contains(&"-y".to_owned()));
}

#[test]
fn without_sound_there_is_one_input_and_no_audio_codec() {
    let file = PathBuf::from("a.mp4");
    let words = words(&recipe(&file, false));
    assert_eq!(words.iter().filter(|word| *word == "-i").count(), 1);
    assert!(!words.contains(&"pulse".to_owned()));
    assert!(!words.contains(&"-c:a".to_owned()));
}

#[test]
fn with_sound_the_microphone_is_a_second_input_before_the_encoding() {
    let file = PathBuf::from("a.mp4");
    let words = words(&recipe(&file, true));
    assert_eq!(words.iter().filter(|word| *word == "-i").count(), 2);
    let pulse = words.iter().position(|word| word == "pulse").unwrap();
    let encode = words.iter().position(|word| word == "-c:v").unwrap();
    assert!(pulse < encode, "the inputs come before the encoding");
    assert_eq!(after(&words, "-c:a"), Some("aac"));
}

#[test]
fn the_size_is_made_even_and_the_rate_steady() {
    let file = PathBuf::from("a.mp4");
    let words = words(&recipe(&file, false));
    let filter = after(&words, "-vf").unwrap();
    assert!(filter.contains("trunc(iw/2)*2") && filter.contains("trunc(ih/2)*2"));
    assert!(filter.contains("format=yuv420p") && filter.contains("fps=30"));
}

#[test]
fn a_name_with_spaces_or_dashes_is_one_argument_and_not_an_option() {
    let file = PathBuf::from("/home/u/My Videos/-rf x.mp4");
    let args = arguments(&recipe(&file, false));
    assert_eq!(args.last().unwrap(), "/home/u/My Videos/-rf x.mp4");
}
