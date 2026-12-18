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
fn with_control_plus_and_minus_change_the_size_of_things() {
    let ctrl = ModifiersState {
        ctrl: true,
        ..held(false)
    };
    for (key, sizing) in [
        (Keysym::plus, Sizing::Larger),
        (Keysym::equal, Sizing::Larger),
        (Keysym::KP_Add, Sizing::Larger),
        (Keysym::minus, Sizing::Smaller),
        (Keysym::KP_Subtract, Sizing::Smaller),
        (Keysym::_0, Sizing::Automatic),
        (Keysym::KP_0, Sizing::Automatic),
    ] {
        assert_eq!(action(&ctrl, key), Some(Action::Size(sizing)), "{key:?}");
    }
    assert_eq!(action(&ctrl, Keysym::_1), None);
    assert_eq!(action(&held(false), Keysym::plus), None);
}

#[test]
fn with_control_a_direction_resizes_the_window() {
    let ctrl = ModifiersState {
        ctrl: true,
        ..held(false)
    };
    for (key, direction) in [
        (Keysym::Left, Direction::Left),
        (Keysym::Right, Direction::Right),
        (Keysym::Up, Direction::Up),
        (Keysym::Down, Direction::Down),
    ] {
        assert_eq!(action(&ctrl, key), Some(Action::Resize(direction)));
    }
}

#[test]
fn the_mode_of_resizing_starts_with_a_key_and_then_the_directions_need_no_modifier() {
    assert_eq!(
        action(&held(false), Keysym::z),
        Some(Action::ResizeMode(true))
    );
    assert_eq!(
        resizing(Keysym::Left),
        Some(Action::Resize(Direction::Left))
    );
    assert_eq!(resizing(Keysym::j), Some(Action::Resize(Direction::Left)));
    assert_eq!(resizing(Keysym::Escape), Some(Action::ResizeMode(false)));
    assert_eq!(resizing(Keysym::Return), Some(Action::ResizeMode(false)));
    assert_eq!(resizing(Keysym::a), None);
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
fn the_power_button_is_left_to_the_session_service() {
    assert_eq!(hardware(Keysym::XF86_PowerOff), Some(Action::PowerButton));
}

#[test]
fn the_keys_of_the_laptop_are_done_by_sysdeck() {
    for (key, flag, word) in [
        (Keysym::XF86_AudioRaiseVolume, "--volume", "up"),
        (Keysym::XF86_AudioLowerVolume, "--volume", "down"),
        (Keysym::XF86_AudioMute, "--volume", "mute"),
        (Keysym::XF86_AudioMicMute, "--volume", "mic-mute"),
        (Keysym::XF86_MonBrightnessUp, "--brightness", "screen-up"),
        (
            Keysym::XF86_MonBrightnessDown,
            "--brightness",
            "screen-down",
        ),
        (Keysym::XF86_KbdBrightnessUp, "--brightness", "keyboard-up"),
        (
            Keysym::XF86_KbdBrightnessDown,
            "--brightness",
            "keyboard-down",
        ),
        (Keysym::XF86_KbdLightOnOff, "--brightness", "keyboard-cycle"),
        (Keysym::XF86_AudioPlay, "--media", "play-pause"),
        (Keysym::XF86_AudioPause, "--media", "play-pause"),
        (Keysym::XF86_AudioNext, "--media", "next"),
        (Keysym::XF86_AudioPrev, "--media", "previous"),
        (Keysym::XF86_AudioStop, "--media", "stop"),
    ] {
        assert_eq!(hardware(key), Some(Action::Sysdeck(flag, word)));
    }
    assert_eq!(hardware(Keysym::f), None);
}

#[test]
fn the_print_key_asks_for_what_is_held_with_it() {
    let held = |alt, shift, ctrl| ModifiersState {
        alt,
        shift,
        ctrl,
        ..Default::default()
    };
    let print = |modifiers| action(&modifiers, Keysym::Print);
    let shot = |shot| Some(Action::Screenshot(shot));
    assert_eq!(print(held(false, false, false)), shot(Shot::Area));
    assert_eq!(print(held(false, true, false)), shot(Shot::Screen));
    assert_eq!(print(held(true, false, false)), shot(Shot::Window));
    assert_eq!(print(held(true, true, false)), shot(Shot::Window));
    // With Ctrl it records: Shift adds the sound.
    assert_eq!(
        print(held(false, false, true)),
        Some(Action::Record { sound: false })
    );
    assert_eq!(
        print(held(false, true, true)),
        Some(Action::Record { sound: true })
    );
    // With Alt too, a part of the screen. The consoles are the function keys, not this one.
    assert_eq!(
        print(held(true, false, true)),
        Some(Action::RecordArea { sound: false })
    );
    assert_eq!(
        print(held(true, true, true)),
        Some(Action::RecordArea { sound: true })
    );
}

#[test]
fn the_other_shortcuts() {
    let plain = [
        (Keysym::Return, Action::Terminal),
        (Keysym::d, Action::Launcher),
        (Keysym::c, Action::Clipboard),
        (Keysym::f, Action::Fullscreen),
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
    assert_eq!(action(&held(true), Keysym::p), Some(Action::Session));
    assert_eq!(action(&held(false), Keysym::p), None);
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

#[test]
fn the_key_of_the_touchpad_is_the_one_of_the_kernel_plus_eight() {
    assert_eq!(TOUCHPAD_CODE, 538);
    assert_eq!(
        hardware(Keysym::XF86_TouchpadToggle),
        Some(Action::Touchpad)
    );
    assert_eq!(hardware(Keysym::a), None);
}

#[test]
fn the_key_of_recording_a_window_is_r_and_with_shift_the_sound_too() {
    assert_eq!(
        action(&held(false), Keysym::r),
        Some(Action::RecordWindow { sound: false })
    );
    assert_eq!(
        action(&held(true), Keysym::r),
        Some(Action::RecordWindow { sound: true })
    );
    // Without Alt it is the key of a program.
    assert_eq!(action(&ModifiersState::default(), Keysym::r), None);
}

#[test]
fn ctrl_and_pause_pauses_the_recording_and_pause_alone_is_for_the_program() {
    let ctrl = ModifiersState {
        ctrl: true,
        ..ModifiersState::default()
    };
    assert_eq!(action(&ctrl, Keysym::Pause), Some(Action::PauseRecording));
    let ctrl_shift = ModifiersState {
        shift: true,
        ..ctrl
    };
    assert_eq!(
        action(&ctrl_shift, Keysym::Pause),
        Some(Action::PauseRecording)
    );
    assert_eq!(action(&ModifiersState::default(), Keysym::Pause), None);
}

#[test]
fn escape_with_the_main_modifier_takes_the_keys_back_and_nothing_else_does() {
    assert!(takes_keys_back(&held(false), Keysym::Escape));
    assert!(takes_keys_back(&held(true), Keysym::Escape));
    // Without the modifier, or with the logo key too, Escape is the program's.
    assert!(!takes_keys_back(&ModifiersState::default(), Keysym::Escape));
    let logo = ModifiersState {
        logo: true,
        ..held(false)
    };
    assert!(!takes_keys_back(&logo, Keysym::Escape));
    assert!(!takes_keys_back(&held(false), Keysym::Return));
}

#[test]
fn the_key_that_takes_the_keys_back_is_no_shortcut_of_another_kind() {
    assert_eq!(action(&held(false), Keysym::Escape), None);
    assert_eq!(action(&held(true), Keysym::Escape), None);
}

#[test]
fn the_shortcuts_of_the_marks_and_the_scratchpad() {
    use crate::marking::Marking;
    assert_eq!(
        action(&held(false), Keysym::m),
        Some(Action::Mark(Marking::Set))
    );
    assert_eq!(
        action(&held(false), Keysym::apostrophe),
        Some(Action::Mark(Marking::Jump))
    );
    assert_eq!(
        action(&held(false), Keysym::minus),
        Some(Action::Scratchpad)
    );
    assert_eq!(
        action(&held(true), Keysym::minus),
        Some(Action::ToScratchpad)
    );
}

#[test]
fn only_letters_and_digits_name_a_mark() {
    assert_eq!(mark_name(Keysym::a), Some('a'));
    assert_eq!(mark_name(Keysym::A), Some('A'));
    assert_eq!(mark_name(Keysym::_7), Some('7'));
    assert_eq!(mark_name(Keysym::Escape), None);
    assert_eq!(mark_name(Keysym::space), None);
    assert_eq!(mark_name(Keysym::ntilde), None);
}

#[test]
fn the_keys_of_the_projector_the_screen_saver_and_sleep_need_no_modifier() {
    let none = ModifiersState::default();
    assert_eq!(action(&none, Keysym::XF86_Display), Some(Action::Project));
    assert_eq!(action(&none, Keysym::XF86_ScreenSaver), Some(Action::Lock));
    assert_eq!(action(&none, Keysym::XF86_Sleep), Some(Action::Session));
    assert_eq!(action(&none, Keysym::XF86_Suspend), Some(Action::Session));
    // They are not for behind the lock, as the keys of the volume are.
    for key in [
        Keysym::XF86_Display,
        Keysym::XF86_ScreenSaver,
        Keysym::XF86_Sleep,
        Keysym::XF86_Suspend,
    ] {
        assert_eq!(hardware(key), None, "{key:?}");
    }
    // Nor does a plain `o` do anything: it is for the program.
    assert_eq!(action(&none, Keysym::o), None);
    let alt = ModifiersState {
        alt: true,
        ..ModifiersState::default()
    };
    assert_eq!(action(&alt, Keysym::o), Some(Action::Project));
}
