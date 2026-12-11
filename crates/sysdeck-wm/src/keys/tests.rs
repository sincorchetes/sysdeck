use super::*;

fn held(shift: bool) -> ModifiersState {
    ModifiersState {
        alt: true,
        shift,
        ..ModifiersState::default()
    }
}

#[test]
fn without_alt_alone_every_key_is_the_clients() {
    let none = ModifiersState::default();
    let ctrl = ModifiersState {
        ctrl: true,
        ..held(false)
    };
    let logo = ModifiersState {
        logo: true,
        ..held(false)
    };
    for modifiers in [none, ctrl, logo] {
        assert_eq!(action(&modifiers, Keysym::Return), None);
    }
}

#[test]
fn a_direction_moves_the_focus_and_with_shift_the_window() {
    let keys = [
        (Keysym::Left, Direction::Left),
        (Keysym::j, Direction::Left),
        (Keysym::Down, Direction::Down),
        (Keysym::k, Direction::Down),
        (Keysym::Up, Direction::Up),
        (Keysym::l, Direction::Up),
        (Keysym::Right, Direction::Right),
        (Keysym::semicolon, Direction::Right),
        (Keysym::ntilde, Direction::Right),
    ];
    for (key, direction) in keys {
        assert_eq!(action(&held(false), key), Some(Action::Focus(direction)));
        assert_eq!(action(&held(true), key), Some(Action::Move(direction)));
    }
}

#[test]
fn a_digit_shows_a_workspace_and_with_shift_sends_the_window() {
    for (key, number) in [(Keysym::_1, 1), (Keysym::_9, 9), (Keysym::_0, 10)] {
        let number = WorkspaceNumber::new(number).unwrap();
        assert_eq!(action(&held(false), key), Some(Action::Show(number)));
        assert_eq!(action(&held(true), key), Some(Action::SendTo(number)));
    }
}

#[test]
fn the_other_shortcuts() {
    let plain = [
        (Keysym::Return, Action::Terminal),
        (Keysym::d, Action::Launcher),
        (Keysym::space, Action::FocusMode),
        (Keysym::h, Action::Split(Axis::Horizontal)),
        (Keysym::v, Action::Split(Axis::Vertical)),
        (Keysym::s, Action::Layout(Layout::Stacking)),
        (Keysym::w, Action::Layout(Layout::Tabbed)),
        (Keysym::e, Action::Layout(Layout::SplitHorizontal)),
    ];
    for (key, expected) in plain {
        assert_eq!(action(&held(false), key), Some(expected));
    }
    assert_eq!(action(&held(true), Keysym::space), Some(Action::Float));
    assert_eq!(action(&held(true), Keysym::x), Some(Action::Lock));
    assert_eq!(action(&held(true), Keysym::q), Some(Action::Close));
    assert_eq!(action(&held(true), Keysym::e), Some(Action::Quit));
    assert_eq!(action(&held(false), Keysym::q), None);
    assert_eq!(action(&held(false), Keysym::a), None);
    assert_eq!(action(&held(true), Keysym::h), None);
}

#[test]
fn the_switch_symbols_name_their_console() {
    assert_eq!(console(Keysym::XF86_Switch_VT_1), Some(1));
    assert_eq!(console(Keysym::XF86_Switch_VT_12), Some(12));
    assert_eq!(console(Keysym::F1), None);
    assert_eq!(
        console(Keysym::new(Keysym::XF86_Switch_VT_12.raw() + 1)),
        None
    );
}
