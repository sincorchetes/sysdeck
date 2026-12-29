use super::*;

fn none() -> Modifiers {
    Modifiers::default()
}

fn with(ctrl: bool, alt: bool, shift: bool) -> Modifiers {
    Modifiers {
        ctrl,
        alt,
        shift,
        ..none()
    }
}

fn plain(keysym: Keysym) -> Option<Vec<u8>> {
    bytes(keysym, None, none(), false)
}

#[test]
fn text_goes_as_the_layout_made_it() {
    assert_eq!(
        bytes(Keysym::eacute, Some("é"), none(), false),
        Some("é".as_bytes().to_vec())
    );
    assert_eq!(
        bytes(Keysym::a, Some("a"), none(), false),
        Some(b"a".to_vec())
    );
    assert_eq!(
        bytes(Keysym::a, Some("A"), with(false, false, true), false),
        Some(b"A".to_vec())
    );
}

#[test]
fn a_key_that_made_no_text_writes_nothing() {
    assert_eq!(bytes(Keysym::a, None, none(), false), None);
    assert_eq!(bytes(Keysym::a, Some(""), none(), false), None);
    assert_eq!(plain(Keysym::Shift_L), None);
    assert_eq!(plain(Keysym::Control_L), None);
    assert_eq!(plain(Keysym::Caps_Lock), None);
}

#[test]
fn the_keys_of_a_terminal_go_as_it_writes_them() {
    assert_eq!(plain(Keysym::Return), Some(b"\r".to_vec()));
    assert_eq!(plain(Keysym::KP_Enter), Some(b"\r".to_vec()));
    assert_eq!(plain(Keysym::Tab), Some(b"\t".to_vec()));
    assert_eq!(plain(Keysym::BackSpace), Some(vec![0x7f]));
    assert_eq!(plain(Keysym::Escape), Some(vec![0x1b]));
    assert_eq!(plain(Keysym::Up), Some(b"\x1b[A".to_vec()));
    assert_eq!(plain(Keysym::Down), Some(b"\x1b[B".to_vec()));
    assert_eq!(plain(Keysym::Right), Some(b"\x1b[C".to_vec()));
    assert_eq!(plain(Keysym::Left), Some(b"\x1b[D".to_vec()));
    assert_eq!(plain(Keysym::Home), Some(b"\x1b[H".to_vec()));
    assert_eq!(plain(Keysym::End), Some(b"\x1b[F".to_vec()));
    assert_eq!(plain(Keysym::Insert), Some(b"\x1b[2~".to_vec()));
    assert_eq!(plain(Keysym::Delete), Some(b"\x1b[3~".to_vec()));
    assert_eq!(plain(Keysym::Page_Up), Some(b"\x1b[5~".to_vec()));
    assert_eq!(plain(Keysym::Page_Down), Some(b"\x1b[6~".to_vec()));
}

#[test]
fn the_keypad_keys_are_the_same_keys() {
    for (pad, key) in [
        (Keysym::KP_Up, Keysym::Up),
        (Keysym::KP_Down, Keysym::Down),
        (Keysym::KP_Left, Keysym::Left),
        (Keysym::KP_Right, Keysym::Right),
        (Keysym::KP_Home, Keysym::Home),
        (Keysym::KP_End, Keysym::End),
        (Keysym::KP_Page_Up, Keysym::Page_Up),
        (Keysym::KP_Page_Down, Keysym::Page_Down),
        (Keysym::KP_Insert, Keysym::Insert),
        (Keysym::KP_Delete, Keysym::Delete),
        (Keysym::KP_Tab, Keysym::Tab),
    ] {
        assert_eq!(plain(pad), plain(key), "{pad:?}");
        assert!(plain(pad).is_some());
    }
}

#[test]
fn the_function_keys_go_as_xterm_writes_them() {
    let keys = [
        Keysym::F1,
        Keysym::F2,
        Keysym::F3,
        Keysym::F4,
        Keysym::F5,
        Keysym::F6,
        Keysym::F7,
        Keysym::F8,
        Keysym::F9,
        Keysym::F10,
        Keysym::F11,
        Keysym::F12,
    ];
    let wanted: [&[u8]; 12] = [
        b"\x1bOP",
        b"\x1bOQ",
        b"\x1bOR",
        b"\x1bOS",
        b"\x1b[15~",
        b"\x1b[17~",
        b"\x1b[18~",
        b"\x1b[19~",
        b"\x1b[20~",
        b"\x1b[21~",
        b"\x1b[23~",
        b"\x1b[24~",
    ];
    for (key, bytes) in keys.into_iter().zip(wanted) {
        assert_eq!(plain(key), Some(bytes.to_vec()), "{key:?}");
    }
    assert_eq!(plain(Keysym::F13), None);
}

#[test]
fn shift_and_tab_is_back_tab_with_no_modifier_of_its_own() {
    assert_eq!(
        bytes(Keysym::ISO_Left_Tab, None, with(false, false, true), false),
        Some(b"\x1b[Z".to_vec())
    );
    assert_eq!(plain(Keysym::ISO_Left_Tab), Some(b"\x1b[Z".to_vec()));
}

#[test]
fn modifiers_are_numbered_as_xterm_numbers_them() {
    let up = |ctrl, alt, shift| bytes(Keysym::Up, None, with(ctrl, alt, shift), false);
    assert_eq!(up(false, false, true), Some(b"\x1b[1;2A".to_vec()));
    assert_eq!(up(false, true, false), Some(b"\x1b[1;3A".to_vec()));
    assert_eq!(up(true, false, false), Some(b"\x1b[1;5A".to_vec()));
    assert_eq!(up(true, true, true), Some(b"\x1b[1;8A".to_vec()));
}

#[test]
fn the_cursor_of_an_application_is_asked_with_o() {
    assert_eq!(
        bytes(Keysym::Up, None, none(), true),
        Some(b"\x1bOA".to_vec())
    );
    assert_eq!(
        bytes(Keysym::Up, None, with(true, false, false), true),
        Some(b"\x1b[1;5A".to_vec())
    );
}

#[test]
fn control_and_alt_use_the_key_and_not_the_text() {
    // The layout makes "\u{3}" of Ctrl and C: the program wants that byte, from the key.
    assert_eq!(
        bytes(Keysym::c, Some("\u{3}"), with(true, false, false), false),
        Some(vec![3])
    );
    assert_eq!(
        bytes(Keysym::c, None, with(true, false, false), false),
        Some(vec![3])
    );
    assert_eq!(
        bytes(Keysym::d, Some("\u{4}"), with(true, false, false), false),
        Some(vec![4])
    );
    assert_eq!(
        bytes(Keysym::space, Some(" "), with(true, false, false), false),
        Some(vec![0])
    );
    assert_eq!(
        bytes(Keysym::x, Some("x"), with(false, true, false), false),
        Some(b"\x1bx".to_vec())
    );
    assert_eq!(
        bytes(Keysym::x, None, with(true, true, false), false),
        Some(vec![0x1b, 24])
    );
    // A key that is no character, held with Ctrl, writes nothing.
    assert_eq!(
        bytes(Keysym::Shift_L, None, with(true, false, false), false),
        None
    );
}

#[test]
fn a_key_with_the_logo_key_is_the_compositors() {
    let logo = Modifiers {
        logo: true,
        ..none()
    };
    assert_eq!(bytes(Keysym::a, Some("a"), logo, false), None);
    assert_eq!(bytes(Keysym::Return, None, logo, false), None);
}

#[test]
fn caps_lock_and_num_lock_do_not_change_what_is_written() {
    let locks = Modifiers {
        caps_lock: true,
        num_lock: true,
        ..none()
    };
    assert_eq!(
        bytes(Keysym::Up, None, locks, false),
        Some(b"\x1b[A".to_vec())
    );
    assert_eq!(
        bytes(Keysym::a, Some("A"), locks, false),
        Some(b"A".to_vec())
    );
}
