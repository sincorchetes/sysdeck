#![allow(clippy::unwrap_used)]

use sysdeck_compositor::input::keyboard::ModifiersState;

use super::*;
use crate::keys::{Action, action};
use crate::wmconf::{Found, WmConf};

#[test]
fn each_key_of_a_radio_has_its_word_and_other_keys_have_none() {
    assert_eq!(word_of(Keysym::XF86_WLAN), Some("wifi"));
    assert_eq!(word_of(Keysym::XF86_Bluetooth), Some("bluetooth"));
    assert_eq!(word_of(Keysym::XF86_RFKill), Some("airplane"));
    for key in [Keysym::a, Keysym::XF86_Mail, Keysym::XF86_AudioMute] {
        assert_eq!(word_of(key), None, "{key:?}");
    }
}

#[test]
fn the_default_is_sysdeck_with_the_word_and_a_modifier_does_not_change_it() {
    let alt = ModifiersState {
        alt: true,
        ..ModifiersState::default()
    };
    for held in [&ModifiersState::default(), &alt] {
        assert_eq!(
            action(held, Keysym::XF86_RFKill),
            Some(Action::Sysdeck("--radio", "airplane"))
        );
        assert_eq!(
            action(held, Keysym::XF86_WLAN),
            Some(Action::Sysdeck("--radio", "wifi"))
        );
        assert_eq!(
            action(held, Keysym::XF86_Bluetooth),
            Some(Action::Sysdeck("--radio", "bluetooth"))
        );
    }
}

#[test]
fn a_binding_of_the_file_wins_and_unbind_leaves_the_key_to_the_program() {
    let bare = ModifiersState::default();
    let found = |text: &str| {
        WmConf::parse(text)
            .unwrap()
            .find(&bare, false, Keysym::XF86_WLAN)
    };

    assert!(matches!(
        found("bind XF86WLAN exec my-radio\n"),
        Found::Bound(Action::Exec(_))
    ));
    assert!(matches!(found("unbind XF86WLAN\n"), Found::Unbound));
    assert!(matches!(found("\n"), Found::Nothing));
}
