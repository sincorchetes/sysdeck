use super::*;

fn key(code: u32, pressed: bool) -> Key {
    Key {
        code,
        pressed,
        time: 7,
    }
}

fn down(code: u32) -> Key {
    key(code, true)
}

fn up(code: u32) -> Key {
    key(code, false)
}

const F1: u32 = 59;
const A: u32 = 30;

#[test]
fn a_function_key_is_the_console_of_its_number() {
    assert_eq!(console_of(58), None, "the key before F1");
    for (code, console) in [(59, 1), (60, 2), (64, 6), (68, 10), (87, 11), (88, 12)] {
        assert_eq!(console_of(code), Some(console), "{code}");
    }
    for code in [0, A, 69, 70, 86, 89, 100, u32::MAX] {
        assert_eq!(console_of(code), None, "{code}");
    }
}

#[test]
fn a_key_that_is_not_a_chord_goes_to_the_client_as_it_came() {
    let mut chords = Chords::default();
    for key in [down(A), up(A), down(F1), up(F1)] {
        assert_eq!(chords.feed(key), Outcome::Forward(key));
    }
}

#[test]
fn control_and_alt_with_a_function_key_ask_for_the_console_and_nothing_is_forwarded_of_it() {
    let mut chords = Chords::default();
    assert_eq!(
        chords.feed(down(LEFT_CTRL)),
        Outcome::Forward(down(LEFT_CTRL))
    );
    assert_eq!(
        chords.feed(down(LEFT_ALT)),
        Outcome::Forward(down(LEFT_ALT))
    );
    assert_eq!(chords.feed(down(F1 + 2)), Outcome::Switch(3));
    // Its release, and even after the modifiers are let go, is not for the client.
    assert_eq!(chords.feed(up(LEFT_ALT)), Outcome::Forward(up(LEFT_ALT)));
    assert_eq!(chords.feed(up(F1 + 2)), Outcome::Dropped);
    assert_eq!(chords.feed(up(LEFT_CTRL)), Outcome::Forward(up(LEFT_CTRL)));
    // And the key is the client's again afterwards.
    assert_eq!(chords.feed(down(F1 + 2)), Outcome::Forward(down(F1 + 2)));
}

#[test]
fn both_modifiers_are_needed_and_either_side_will_do() {
    for (ctrl, alt) in [
        (LEFT_CTRL, LEFT_ALT),
        (RIGHT_CTRL, RIGHT_ALT),
        (LEFT_CTRL, RIGHT_ALT),
        (RIGHT_CTRL, LEFT_ALT),
    ] {
        let mut chords = Chords::default();
        chords.feed(down(ctrl));
        chords.feed(down(alt));
        assert_eq!(chords.feed(down(88)), Outcome::Switch(12), "{ctrl} {alt}");
    }
    let mut only_control = Chords::default();
    only_control.feed(down(LEFT_CTRL));
    assert_eq!(only_control.feed(down(F1)), Outcome::Forward(down(F1)));
    let mut only_alt = Chords::default();
    only_alt.feed(down(LEFT_ALT));
    assert_eq!(only_alt.feed(down(F1)), Outcome::Forward(down(F1)));
}

#[test]
fn a_modifier_that_was_let_go_is_not_held() {
    let mut chords = Chords::default();
    chords.feed(down(LEFT_CTRL));
    chords.feed(down(LEFT_ALT));
    chords.feed(up(LEFT_ALT));
    assert_eq!(chords.feed(down(F1)), Outcome::Forward(down(F1)));
    // Two control keys held are two: letting one go leaves the other.
    let mut both = Chords::default();
    both.feed(down(LEFT_CTRL));
    both.feed(down(RIGHT_CTRL));
    both.feed(up(LEFT_CTRL));
    both.feed(down(LEFT_ALT));
    assert_eq!(both.feed(down(F1)), Outcome::Switch(1));
}

#[test]
fn a_release_with_nothing_held_does_not_count_below_zero_and_a_pile_of_presses_does_not_overflow() {
    let mut chords = Chords::default();
    chords.feed(up(LEFT_CTRL));
    chords.feed(up(LEFT_ALT));
    chords.feed(down(LEFT_CTRL));
    chords.feed(down(LEFT_ALT));
    assert_eq!(
        chords.feed(down(F1)),
        Outcome::Switch(1),
        "one press is one, whatever came before"
    );
    let mut pile = Chords::default();
    for _ in 0..1000 {
        pile.feed(down(LEFT_CTRL));
        pile.feed(down(LEFT_ALT));
    }
    assert_eq!(pile.feed(down(F1)), Outcome::Switch(1));
}

#[test]
fn the_function_keys_after_the_first_ask_for_their_own_console() {
    for (code, console) in [(59, 1), (63, 5), (68, 10), (87, 11), (88, 12)] {
        let mut chords = Chords::default();
        chords.feed(down(LEFT_CTRL));
        chords.feed(down(RIGHT_ALT));
        assert_eq!(chords.feed(down(code)), Outcome::Switch(console));
    }
}

#[test]
fn the_nodes_of_input_are_in_the_order_of_their_numbers_and_nothing_else_is_one() {
    let dir = std::env::temp_dir().join(format!("kiosk-nodes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in [
        "event0", "event10", "event2", "event", "eventX", "event1a", "mouse0", "mice", "event-1",
        "event 3",
    ] {
        std::fs::write(dir.join(name), b"").unwrap();
    }
    let names: Vec<_> = event_nodes(&dir)
        .unwrap()
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(names, ["event0", "event2", "event10"]);
}

#[test]
fn a_folder_that_is_not_there_is_an_error() {
    assert!(event_nodes(Path::new("/no/such/folder")).is_err());
}

#[test]
fn a_key_is_for_the_client_only_while_the_console_is_ours_and_a_console_may_always_be_asked_for() {
    let key = Key {
        code: 30,
        pressed: true,
        time: 7,
    };
    assert_eq!(act(Outcome::Forward(key), true), Action::Send(key));
    assert_eq!(act(Outcome::Forward(key), false), Action::Nothing);
    assert_eq!(act(Outcome::Switch(3), true), Action::Console(3));
    assert_eq!(act(Outcome::Switch(3), false), Action::Console(3));
    assert_eq!(act(Outcome::Dropped, true), Action::Nothing);
    assert_eq!(act(Outcome::Dropped, false), Action::Nothing);
}
