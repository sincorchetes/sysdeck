use super::*;
use crate::quality::Quality;
use crate::sound::Sound;
use std::path::PathBuf;

/// What the table of `cli` and `from_parsed` make of the words: the arguments, or what was said.
fn parsed(words: &[&str]) -> Result<Args, String> {
    let words: Vec<OsString> = words.iter().map(OsString::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    crate::cli::read(&words, "en-US", &mut out, &mut err)
        .map_err(|_| String::from_utf8(err).unwrap())
}

#[test]
fn with_nothing_it_records_the_first_screen_whole_and_without_sound() {
    assert_eq!(parsed(&[]), Ok(Args::default()));
}

#[test]
fn the_sound_and_the_screen_are_asked_for_in_any_order() {
    let wanted = || Args {
        sound: Sound::Desktop,
        output: Some("DP-1".to_owned()),
        area: None,
        window: None,
        ..Args::default()
    };
    assert_eq!(
        parsed(&["--sound", "desktop", "--output", "DP-1"]),
        Ok(wanted())
    );
    assert_eq!(
        parsed(&["--output", "DP-1", "--sound", "desktop"]),
        Ok(wanted())
    );
}

#[test]
fn a_part_of_the_screen_is_four_numbers() {
    let args = parsed(&["--output", "DP-1", "--area", "10", "20", "300", "200"]).unwrap();
    let crop = Crop {
        x: 10,
        y: 20,
        width: 300,
        height: 200,
    };
    assert_eq!(args.area, Some(crop));
    assert_eq!(args.output.as_deref(), Some("DP-1"));
}

#[test]
fn a_part_that_is_missing_numbers_or_is_nothing_is_refused() {
    for wrong in [
        &["--area"][..],
        &["--area", "1", "2", "3"],
        &["--area", "1", "2", "3", "x"],
        &["--area", "-1", "2", "3", "4"],
        &["--area", "1", "2", "0", "4"],
        &["--area", "1", "2", "3", "0"],
        &["--area", "1", "2", "3", "99999999999"],
    ] {
        assert!(parsed(wrong).is_err(), "{wrong:?}");
    }
}

#[test]
fn anything_else_is_refused() {
    assert!(parsed(&["--output"]).is_err());
    assert!(parsed(&["--format", "gif"]).is_err());
    assert!(parsed(&["file.mp4"]).is_err());
}

#[test]
fn a_name_that_is_too_long_is_cut() {
    let long = "x".repeat(500);
    let args = parsed(&["--output", &long]).unwrap();
    assert_eq!(args.output.unwrap().chars().count(), LONGEST);
}

#[test]
fn each_sound_is_asked_for_by_its_word() {
    for (word, sound) in [
        ("mic", Sound::Microphone),
        ("desktop", Sound::Desktop),
        ("both", Sound::Both),
    ] {
        assert_eq!(parsed(&["--sound", word]).unwrap().sound, sound, "{word}");
    }
}

#[test]
fn a_sound_with_no_word_or_a_word_that_is_not_one_is_refused() {
    assert!(parsed(&["--sound"]).is_err());
    assert!(parsed(&["--sound", "loud"]).is_err());
    // The word is not taken from what follows: that is another option.
    assert!(parsed(&["--sound", "--output", "DP-1"]).is_err());
}

#[test]
fn a_window_is_asked_for_by_its_identifier_and_is_what_is_recorded() {
    let args = parsed(&["--sound", "desktop", "--window", "Ab3x9"]).unwrap();
    assert_eq!(args.window.as_deref(), Some("Ab3x9"));
    assert_eq!(args.target(), Target::Window("Ab3x9".to_owned()));
    // A screen is recorded when no window is asked for.
    let screen = parsed(&["--output", "DP-1"]).unwrap();
    assert_eq!(screen.target(), Target::Screen(Some("DP-1".to_owned())));
    assert_eq!(parsed(&[]).unwrap().target(), Target::Screen(None));
}

#[test]
fn a_window_that_has_no_identifier_or_one_that_cannot_be_is_refused() {
    let long = "a".repeat(LONGEST + 1);
    for wrong in [
        &["--window"][..],
        &["--window", ""],
        &["--window", "has space"],
        &["--window", "tab\tinside"],
        &["--window", "ñ"],
        &["--window", long.as_str()],
    ] {
        assert!(parsed(wrong).is_err(), "{wrong:?}");
    }
    let longest = "a".repeat(LONGEST);
    assert!(parsed(&["--window", longest.as_str()]).is_ok());
}

#[test]
fn a_window_is_recorded_alone() {
    assert!(parsed(&["--window", "abc", "--output", "DP-1"]).is_err());
    assert!(parsed(&["--window", "abc", "--area", "1", "2", "3", "4"]).is_err());
    assert!(parsed(&["--area", "1", "2", "3", "4", "--window", "abc"]).is_err());
}

#[test]
fn the_quality_is_one_of_three_and_medium_if_it_is_not_said() {
    assert_eq!(parsed(&[]).unwrap().quality, Quality::Medium);
    for (word, quality) in [
        ("low", Quality::Low),
        ("medium", Quality::Medium),
        ("high", Quality::High),
    ] {
        assert_eq!(parsed(&["--quality", word]).unwrap().quality, quality);
    }
    assert!(parsed(&["--quality", "ultra"]).is_err());
    assert!(parsed(&["--quality"]).is_err());
}

#[test]
fn a_folder_is_a_complete_path_with_no_parent_in_it() {
    let folder = parsed(&["--folder", "/home/alice/Clips"]).unwrap().folder;
    assert_eq!(folder, Some(PathBuf::from("/home/alice/Clips")));
    assert_eq!(parsed(&[]).unwrap().folder, None);
    for bad in ["Videos", "", "/home/../etc", "/a/b/.."] {
        assert!(parsed(&["--folder", bad]).is_err(), "{bad}");
    }
    assert!(parsed(&["--folder"]).is_err());
    let long = format!("/{}", "a".repeat(5000));
    assert!(parsed(&["--folder", &long]).is_err());
}
