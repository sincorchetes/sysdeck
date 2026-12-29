//! A change of screen while the client is there: what the output and the window are told.

use super::client::connected;
use super::raw::Output;

const FULLSCREEN: u32 = 2;
const ACTIVATED: u32 = 4;
const CURRENT_AND_PREFERRED: u32 = 3;

/// A screen that is not the one of the tests: smaller, and slower.
const SMALLER: crate::Mode = crate::Mode {
    width: 640,
    height: 480,
    refresh: 50_000,
};

#[test]
fn a_change_of_screen_is_told_to_the_output_and_to_the_window_which_is_given_its_new_size() {
    let mut client = connected();
    let _output = client.output();
    let _window = client.window();
    client.roundtrip().unwrap();
    let before = (client.raw.output.len(), client.raw.configured.len());
    assert!(client.served.resize(SMALLER));
    while client.raw.configured.len() < before.1 + 1 {
        client.roundtrip().unwrap();
    }
    assert_eq!(
        client.raw.output[before.0..],
        [
            Output::Mode {
                flags: CURRENT_AND_PREFERRED,
                width: 640,
                height: 480,
                refresh: 50_000
            },
            Output::Done,
        ]
    );
    assert_eq!(
        client.raw.configured[before.1..],
        [(640, 480, vec![FULLSCREEN, ACTIVATED])]
    );
}

#[test]
fn a_change_of_the_refresh_only_is_told_to_the_output_and_does_not_move_the_window() {
    let mut client = connected();
    let _output = client.output();
    let _window = client.window();
    client.roundtrip().unwrap();
    let before = (client.raw.output.len(), client.raw.configured.len());
    let slower = crate::Mode {
        refresh: 30_000,
        ..super::harness::MODE
    };
    assert!(client.served.resize(slower));
    client.roundtrip().unwrap();
    client.roundtrip().unwrap();
    assert_eq!(client.raw.output.len(), before.0 + 2);
    assert_eq!(
        client.raw.configured.len(),
        before.1,
        "the window is the same size"
    );
}

#[test]
fn the_same_screen_says_nothing_and_one_that_cannot_be_shown_is_refused_and_changes_nothing() {
    let mut client = connected();
    let _output = client.output();
    let _window = client.window();
    client.roundtrip().unwrap();
    let before = (client.raw.output.len(), client.raw.configured.len());
    assert!(client.served.resize(super::harness::MODE));
    for size in [(0, 480), (640, 0), (16_385, 480)] {
        let bad = crate::Mode {
            width: size.0,
            height: size.1,
            refresh: 60_000,
        };
        assert!(!client.served.resize(bad), "{size:?}");
    }
    client.roundtrip().unwrap();
    client.roundtrip().unwrap();
    assert_eq!(
        (client.raw.output.len(), client.raw.configured.len()),
        before
    );
}

#[test]
fn an_output_that_was_let_go_is_not_told_of_the_change() {
    let mut client = connected();
    let first = client.output();
    let _second = client.output();
    client.roundtrip().unwrap();
    first.release();
    client.roundtrip().unwrap();
    let before = client.raw.output.len();
    assert!(client.served.resize(SMALLER));
    client.roundtrip().unwrap();
    client.roundtrip().unwrap();
    // The mode and the end of it, from the one that is held, and nothing from the one that went.
    assert_eq!(
        client.raw.output.len(),
        before + 2,
        "{:?}",
        client.raw.output
    );
}
