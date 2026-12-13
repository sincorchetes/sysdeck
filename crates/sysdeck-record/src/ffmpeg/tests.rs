use std::path::PathBuf;

use super::*;
use crate::sound::Sound;

fn words(recipe: &Recipe<'_>) -> Vec<String> {
    arguments(recipe)
        .iter()
        .map(|word| word.to_string_lossy().into_owned())
        .collect()
}

fn recipe<'a>(file: &'a Path, sound: Sound) -> Recipe<'a> {
    Recipe {
        width: 1920,
        height: 1080,
        pixel: "bgr0",
        sound,
        quality: Quality::default(),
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
    let words = words(&recipe(&file, Sound::Nothing));
    assert_eq!(after(&words, "-pixel_format"), Some("bgr0"));
    assert_eq!(after(&words, "-video_size"), Some("1920x1080"));
    assert_eq!(after(&words, "-framerate"), Some("30"));
    assert_eq!(after(&words, "-i"), Some("pipe:0"));
}

#[test]
fn the_file_comes_last_and_is_never_overwritten() {
    let file = PathBuf::from("/home/u/Videos/a.mp4");
    let words = words(&recipe(&file, Sound::Nothing));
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
    let words = words(&recipe(&file, Sound::Nothing));
    assert_eq!(words.iter().filter(|word| *word == "-i").count(), 1);
    assert!(!words.contains(&"pulse".to_owned()));
    assert!(!words.contains(&"-c:a".to_owned()));
}

#[test]
fn with_sound_the_microphone_is_a_second_input_before_the_encoding() {
    let file = PathBuf::from("a.mp4");
    let words = words(&recipe(&file, Sound::Microphone));
    assert_eq!(words.iter().filter(|word| *word == "-i").count(), 2);
    let pulse = words.iter().position(|word| word == "pulse").unwrap();
    let encode = words.iter().position(|word| word == "-c:v").unwrap();
    assert!(pulse < encode, "the inputs come before the encoding");
    assert_eq!(after(&words, "-c:a"), Some("aac"));
}

#[test]
fn the_size_is_made_even_and_the_rate_steady() {
    let file = PathBuf::from("a.mp4");
    let words = words(&recipe(&file, Sound::Nothing));
    let filter = after(&words, "-vf").unwrap();
    assert!(filter.contains("trunc(iw/2)*2") && filter.contains("trunc(ih/2)*2"));
    assert!(filter.contains("format=yuv420p") && filter.contains("fps=30"));
}

#[test]
fn a_name_with_spaces_or_dashes_is_one_argument_and_not_an_option() {
    let file = PathBuf::from("/home/u/My Videos/-rf x.mp4");
    let args = arguments(&recipe(&file, Sound::Nothing));
    assert_eq!(args.last().unwrap(), "/home/u/My Videos/-rf x.mp4");
}

/// How many of the inputs of the program take sound.
fn pulses(words: &[String]) -> Vec<&str> {
    words
        .windows(4)
        .filter(|four| four[0] == "-f" && four[1] == "pulse" && four[2] == "-i")
        .map(|four| four[3].as_str())
        .collect()
}

#[test]
fn the_microphone_is_the_default_input_and_what_is_played_is_the_monitor_of_the_output() {
    let file = PathBuf::from("a.mp4");
    let mic = words(&recipe(&file, Sound::Microphone));
    assert_eq!(pulses(&mic), ["default"]);
    let desktop = words(&recipe(&file, Sound::Desktop));
    assert_eq!(pulses(&desktop), ["@DEFAULT_MONITOR@"]);
    // One track needs no mixing: the program takes it as it is.
    for one in [&mic, &desktop] {
        assert!(!one.contains(&"-filter_complex".to_owned()));
        assert_eq!(after(one, "-c:a"), Some("aac"));
    }
}

#[test]
fn both_are_two_inputs_mixed_into_the_track_that_goes_with_the_pictures() {
    let file = PathBuf::from("a.mp4");
    let words = words(&recipe(&file, Sound::Both));
    assert_eq!(pulses(&words), ["default", "@DEFAULT_MONITOR@"]);
    // The pictures are the first input, the two sounds the second and the third.
    assert_eq!(words.iter().filter(|word| *word == "-i").count(), 3);
    let mix = after(&words, "-filter_complex").unwrap();
    assert!(mix.starts_with("[1:a][2:a]amix=inputs=2"), "{mix}");
    assert!(mix.ends_with("[sound]"), "{mix}");
    let maps: Vec<&str> = words
        .windows(2)
        .filter(|two| two[0] == "-map")
        .map(|two| two[1].as_str())
        .collect();
    assert_eq!(maps, ["0:v", "[sound]"]);
    assert_eq!(after(&words, "-c:a"), Some("aac"));
}

#[test]
fn every_input_of_sound_comes_before_the_encoding_and_the_file_last() {
    let file = PathBuf::from("a.mp4");
    let words = words(&recipe(&file, Sound::Both));
    let last_input = words.iter().rposition(|word| word == "-i").unwrap();
    let encode = words.iter().position(|word| word == "-c:v").unwrap();
    assert!(last_input < encode);
    assert_eq!(words.last().map(String::as_str), Some("a.mp4"));
}

#[test]
fn a_recording_with_sound_ends_when_the_pictures_do_and_one_without_has_no_need_to() {
    let file = PathBuf::from("a.mp4");
    for sound in [Sound::Microphone, Sound::Desktop, Sound::Both] {
        let words = words(&recipe(&file, sound));
        let shortest = words.iter().position(|word| word == "-shortest").unwrap();
        // It is an option of the output: after what comes in and before the file.
        let last_input = words.iter().rposition(|word| word == "-i").unwrap();
        assert!(shortest > last_input);
        assert!(shortest < words.len() - 1);
    }
    assert!(!words(&recipe(&file, Sound::Nothing)).contains(&"-shortest".to_owned()));
}

#[test]
fn the_quality_is_the_factor_of_the_encoder() {
    for (quality, factor) in [
        (Quality::Low, "28"),
        (Quality::Medium, "23"),
        (Quality::High, "18"),
    ] {
        let recipe = Recipe {
            quality,
            ..recipe(Path::new("/tmp/a.mp4"), Sound::Nothing)
        };
        let words = words(&recipe);
        assert_eq!(after(&words, "-crf"), Some(factor));
    }
}
