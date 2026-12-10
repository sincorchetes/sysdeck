use super::*;

const NONE: KeyModifiers = KeyModifiers::NONE;

fn sgr(event: Mouse, mode: Mode) -> Option<Vec<u8>> {
    report(event, NONE, (2, 5), mode, Encoding::Sgr)
}

#[test]
fn sgr_names_the_button_and_the_cell_counting_from_one() {
    let mode = Mode::AnyMotion;
    let cases = [
        (Mouse::Press(0), "\x1b[<0;6;3M"),
        (Mouse::Press(2), "\x1b[<2;6;3M"),
        (Mouse::Release(1), "\x1b[<1;6;3m"),
        (Mouse::Drag(0), "\x1b[<32;6;3M"),
        (Mouse::Move, "\x1b[<35;6;3M"),
        (Mouse::WheelUp, "\x1b[<64;6;3M"),
        (Mouse::WheelDown, "\x1b[<65;6;3M"),
    ];
    for (event, expected) in cases {
        assert_eq!(sgr(event, mode).unwrap(), expected.as_bytes(), "{event:?}");
    }
}

#[test]
fn each_mode_gets_only_what_it_asked_for() {
    let events = [
        Mouse::Press(0),
        Mouse::Release(0),
        Mouse::Drag(0),
        Mouse::Move,
        Mouse::WheelUp,
    ];
    let cases = [
        (Mode::None, [false, false, false, false, false]),
        (Mode::Press, [true, false, false, false, true]),
        (Mode::PressRelease, [true, true, false, false, true]),
        (Mode::ButtonMotion, [true, true, true, false, true]),
        (Mode::AnyMotion, [true, true, true, true, true]),
    ];
    for (mode, expected) in cases {
        let got = events.map(|event| sgr(event, mode).is_some());
        assert_eq!(got, expected, "{mode:?}");
    }
}

#[test]
fn modifiers_are_added_to_the_button_except_in_the_oldest_mode() {
    let all = KeyModifiers::SHIFT | KeyModifiers::ALT | KeyModifiers::CONTROL;
    let at = |mode| report(Mouse::Press(0), all, (0, 0), mode, Encoding::Sgr).unwrap();
    assert_eq!(at(Mode::PressRelease), b"\x1b[<28;1;1M");
    assert_eq!(at(Mode::Press), b"\x1b[<0;1;1M");
}

#[test]
fn the_old_encoding_sends_printable_bytes_and_one_release_for_every_button() {
    let at = |event| report(event, NONE, (2, 5), Mode::PressRelease, Encoding::Default);
    assert_eq!(at(Mouse::Press(2)).unwrap(), b"\x1b[M\"&#");
    assert_eq!(at(Mouse::Release(2)).unwrap(), b"\x1b[M#&#");
}

#[test]
fn a_cell_the_encoding_cannot_carry_is_not_reported() {
    let at = |col, encoding| report(Mouse::Press(0), NONE, (0, col), Mode::Press, encoding);
    assert_eq!(at(222, Encoding::Default).unwrap()[4], 255);
    assert_eq!(at(223, Encoding::Default), None);
    assert_eq!(
        at(223, Encoding::Utf8).unwrap(),
        "\x1b[M \u{100}!".as_bytes()
    );
    assert_eq!(at(2015, Encoding::Utf8), None);
    assert_eq!(at(u16::MAX, Encoding::Sgr), None);
}

#[test]
fn what_crossterm_saw_is_named_as_terminals_do() {
    let right = MouseButton::Right;
    assert_eq!(
        Mouse::of(MouseEventKind::Down(right)),
        Some(Mouse::Press(2))
    );
    assert_eq!(
        Mouse::of(MouseEventKind::Up(right)),
        Some(Mouse::Release(2))
    );
    let middle = MouseEventKind::Drag(MouseButton::Middle);
    assert_eq!(Mouse::of(middle), Some(Mouse::Drag(1)));
    assert_eq!(Mouse::of(MouseEventKind::Moved), Some(Mouse::Move));
    assert_eq!(Mouse::of(MouseEventKind::ScrollLeft), None);
}
