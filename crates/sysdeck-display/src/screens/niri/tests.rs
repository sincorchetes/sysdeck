use serde_json::json;

use super::*;
use crate::screens::testing::{FakeNiri, desk_screen};

#[test]
fn the_monitors_are_read_with_what_they_do_now() {
    let fake = FakeNiri::start();
    let screens = fake.client().screens().unwrap();
    assert_eq!(screens, [desk_screen()]);
}

#[test]
fn a_monitor_that_is_off_is_told_as_off() {
    let output = json!({"name": "HDMI-A-1", "modes": [], "current_mode": null, "logical": null});
    let screen = screen(&output).unwrap();
    assert!(!screen.now.on);
    assert_eq!(screen.now.scale, None);
}

#[test]
fn a_name_that_is_not_plain_is_left_out() {
    for name in ["", "DP 1", "a\"b", &"x".repeat(33)] {
        assert_eq!(
            screen(&json!({"name": name, "modes": []})),
            None,
            "{name:?}"
        );
    }
}

#[test]
fn every_setting_is_asked_of_niri_in_its_words() {
    let fake = FakeNiri::start();
    let mut wanted = desk_screen().now;
    wanted.scale = Some(1.5);
    wanted.transform = Transform::Quarter;
    fake.client().apply("DP-1", &wanted).unwrap();
    let asked = fake.asked();
    assert_eq!(asked.len(), 5);
    assert_eq!(asked[0]["Output"]["action"], json!("On"));
    assert_eq!(
        asked[2]["Output"]["action"],
        json!({"Scale": {"scale": {"Specific": 1.5}}})
    );
    assert_eq!(
        asked[3]["Output"]["action"],
        json!({"Transform": {"transform": "90"}})
    );
}

#[test]
fn turning_off_is_one_request() {
    let mut off = desk_screen().now;
    off.on = false;
    assert_eq!(actions(&off), [json!("Off")]);
}

#[test]
fn a_refusal_is_an_error_in_niri_words() {
    let fake = FakeNiri::refusing("no such\noutput");
    let error = fake.client().apply("DP-1", &desk_screen().now).unwrap_err();
    assert_eq!(error, "no such output");
}
