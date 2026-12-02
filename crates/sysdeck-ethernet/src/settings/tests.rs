use crossterm::event::KeyCode;
use sysdeck_core::behavior::{MacMode, Metered};
use sysdeck_panel::OptionOutcome;

use super::*;

fn defaults() -> WiredSettings {
    WiredSettings {
        autoconnect: true,
        priority: 0,
        metered: Metered::Unknown,
        mac: MacMode::Default,
        mtu: 0,
        negotiation: Negotiation::Default,
        wake_on_lan: WakeOnLan::Default,
    }
}

fn press(form: &mut OptionForm, keys: &[KeyCode]) {
    for key in keys {
        assert_eq!(form.handle_key(*key), OptionOutcome::Open, "{key:?}");
    }
}

fn go_to(form: &mut OptionForm, row: usize) {
    for _ in 0..8 {
        if form.focus_row() == row {
            return;
        }
        press(form, &[KeyCode::Tab]);
    }
}

#[test]
fn the_form_starts_with_what_the_profile_has() {
    let settings = WiredSettings {
        autoconnect: false,
        priority: -5,
        mtu: 9000,
        negotiation: Negotiation::Fixed {
            speed: 1000,
            full_duplex: true,
        },
        wake_on_lan: WakeOnLan::Magic,
        ..defaults()
    };
    assert_eq!(read(&form("lan", &settings), &settings), Ok(settings));
}

#[test]
fn nothing_changed_reads_back_the_same_for_every_kind_of_value() {
    for settings in [
        defaults(),
        WiredSettings {
            mac: MacMode::Fixed("00:11:22:33:44:55".into()),
            ..defaults()
        },
        WiredSettings {
            wake_on_lan: WakeOnLan::Custom(0x44),
            ..defaults()
        },
        WiredSettings {
            negotiation: Negotiation::Auto,
            metered: Metered::Yes,
            ..defaults()
        },
    ] {
        assert_eq!(
            read(&form("lan", &settings), &settings),
            Ok(settings.clone())
        );
    }
}

#[test]
fn what_is_typed_and_chosen_is_what_is_read() {
    let original = defaults();
    let mut form = form("lan", &original);
    press(&mut form, &[KeyCode::Char(' ')]);
    go_to(&mut form, PRIORITY_ROW);
    press(&mut form, &[KeyCode::Backspace]);
    for c in "-3".chars() {
        press(&mut form, &[KeyCode::Char(c)]);
    }
    go_to(&mut form, MTU);
    for c in "1500".chars() {
        press(&mut form, &[KeyCode::Char(c)]);
    }
    go_to(&mut form, NEGOTIATION);
    press(&mut form, &[KeyCode::Right]);
    go_to(&mut form, WAKE_ON_LAN);
    press(&mut form, &[KeyCode::Left]);
    let read = read(&form, &original).unwrap();
    assert!(!read.autoconnect);
    assert_eq!((read.priority, read.mtu), (-3, 1500));
    assert_eq!(read.negotiation, Negotiation::Auto);
    assert_eq!(
        read.wake_on_lan,
        WakeOnLan::Any,
        "it goes around to the last"
    );
}

#[test]
fn an_empty_mtu_is_automatic_and_a_wrong_number_blames_its_row() {
    let original = defaults();
    let mut form = form("lan", &original);
    assert_eq!(read(&form, &original).unwrap().mtu, 0);
    go_to(&mut form, MTU);
    press(&mut form, &[KeyCode::Char('9')]);
    assert_eq!(read(&form, &original).unwrap_err().0, MTU, "9 is below 68");
    go_to(&mut form, PRIORITY_ROW);
    press(&mut form, &[KeyCode::Char('-'), KeyCode::Char('-')]);
    assert_eq!(
        read(&form, &original).unwrap_err().0,
        PRIORITY_ROW,
        "not a number"
    );
}

#[test]
fn the_speeds_that_can_be_forced_are_all_offered_with_both_duplexes() {
    let all = negotiations();
    assert_eq!(all.len(), 2 + SPEEDS.len() * 2);
    assert!(all.contains(&Negotiation::Fixed {
        speed: 10_000,
        full_duplex: false
    }));
}
