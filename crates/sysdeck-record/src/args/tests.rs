use super::*;

fn parsed(words: &[&str]) -> Result<Args, String> {
    parse(words.iter().map(OsString::from))
}

#[test]
fn with_nothing_it_records_the_first_screen_whole_and_without_sound() {
    assert_eq!(parsed(&[]), Ok(Args::default()));
}

#[test]
fn the_sound_and_the_screen_are_asked_for_in_any_order() {
    let wanted = || Args {
        sound: true,
        output: Some("DP-1".to_owned()),
        area: None,
    };
    assert_eq!(parsed(&["--sound", "--output", "DP-1"]), Ok(wanted()));
    assert_eq!(parsed(&["--output", "DP-1", "--sound"]), Ok(wanted()));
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
