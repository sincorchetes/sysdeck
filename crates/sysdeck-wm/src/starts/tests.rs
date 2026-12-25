#![allow(clippy::unwrap_used)]

use sysdeck_compositor::input::keyboard::ModifiersState;

use super::*;
use crate::keys::{Action, action};
use crate::wmconf::{Found, WmConf};

#[test]
fn the_key_alone_is_the_shortcut_and_with_a_modifier_too() {
    let bare = ModifiersState::default();
    let with_alt = ModifiersState {
        alt: true,
        ..ModifiersState::default()
    };
    for held in [&bare, &with_alt] {
        assert_eq!(
            action(held, Keysym::XF86_Mail),
            Some(Action::Starts(Starts::Mail))
        );
    }
}

#[test]
fn a_binding_of_the_file_wins_and_unbind_leaves_the_key_to_the_program() {
    let bare = ModifiersState::default();
    let found = |text: &str| {
        WmConf::parse(text)
            .unwrap()
            .find(&bare, false, Keysym::XF86_Mail)
    };

    assert!(matches!(
        found("bind XF86Mail exec thunderbird\n"),
        Found::Bound(Action::Exec(_))
    ));
    assert!(matches!(found("unbind XF86Mail\n"), Found::Unbound));
    // Nothing said: the default of `keys::action` is what is left.
    assert!(matches!(found("\n"), Found::Nothing));
}

#[test]
fn each_key_of_a_program_starts_its_own() {
    let all = [
        (Keysym::XF86_Calculator, Starts::Calculator),
        (Keysym::XF86_Explorer, Starts::Files),
        (Keysym::XF86_Mail, Starts::Mail),
        (Keysym::XF86_HomePage, Starts::Web),
        (Keysym::XF86_WWW, Starts::Web),
    ];
    for (key, starts) in all {
        assert_eq!(Starts::of_key(key), Some(starts), "{key:?}");
    }
}

#[test]
fn other_keys_start_nothing() {
    for key in [
        Keysym::a,
        Keysym::Return,
        Keysym::XF86_AudioMute,
        Keysym::XF86_Display,
        Keysym::XF86_Search,
    ] {
        assert_eq!(Starts::of_key(key), None, "{key:?}");
    }
}

#[test]
fn each_one_starts_a_program_of_ours_with_its_own_words() {
    assert_eq!(
        Starts::Calculator.command(),
        ("sysdeck-window", ["--panel", "calc"])
    );
    assert_eq!(
        Starts::Files.command(),
        ("sysdeck-window", ["--panel", "files"])
    );
    assert_eq!(Starts::Mail.command(), ("sysdeck", ["--open", "mail"]));
    assert_eq!(Starts::Web.command(), ("sysdeck", ["--open", "web"]));
}
