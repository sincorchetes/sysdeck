use crossterm::event::KeyCode;
use sysdeck_core::behavior::{MacMode, Metered};
use sysdeck_panel::OptionOutcome;

use super::*;

fn defaults() -> WifiSettings {
    WifiSettings {
        autoconnect: true,
        priority: 0,
        metered: Metered::Unknown,
        mac: MacMode::Default,
        bssid: String::new(),
        band: Band::Any,
        power_save: PowerSave::Default,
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
fn nothing_changed_reads_back_the_same() {
    for settings in [
        defaults(),
        WifiSettings {
            autoconnect: false,
            priority: -5,
            bssid: "AA:BB:CC:DD:EE:FF".into(),
            band: Band::A,
            power_save: PowerSave::Disable,
            ..defaults()
        },
        WifiSettings {
            mac: MacMode::Fixed("00:11:22:33:44:55".into()),
            ..defaults()
        },
    ] {
        assert_eq!(read(&form("cafe", &settings), &settings), Ok(settings));
    }
}

#[test]
fn what_is_typed_and_chosen_is_what_is_read() {
    let original = defaults();
    let mut form = form("cafe", &original);
    go_to(&mut form, BSSID);
    for c in "aa:bb:cc:dd:ee:ff".chars() {
        press(&mut form, &[KeyCode::Char(c)]);
    }
    go_to(&mut form, BAND);
    press(&mut form, &[KeyCode::Right, KeyCode::Right]);
    go_to(&mut form, POWER);
    press(&mut form, &[KeyCode::Left]);
    let read = read(&form, &original).unwrap();
    assert_eq!(read.bssid, "aa:bb:cc:dd:ee:ff");
    assert_eq!((read.band, read.power_save), (Band::Bg, PowerSave::Enable));
}

#[test]
fn the_access_point_takes_only_hex_digits_and_colons_up_to_an_address() {
    let mut form = form("cafe", &defaults());
    go_to(&mut form, BSSID);
    for c in "zzaa:q".chars() {
        press(&mut form, &[KeyCode::Char(c)]);
    }
    assert_eq!(form.typed(BSSID), "aa:");
    for _ in 0..30 {
        press(&mut form, &[KeyCode::Char('f')]);
    }
    assert_eq!(form.typed(BSSID).len(), MAX_ADDRESS);
}

#[test]
fn an_access_point_that_is_not_an_address_blames_its_row() {
    let original = defaults();
    let mut form = form("cafe", &original);
    go_to(&mut form, BSSID);
    for c in "aa:bb".chars() {
        press(&mut form, &[KeyCode::Char(c)]);
    }
    assert_eq!(read(&form, &original).unwrap_err().0, BSSID);
}

#[test]
fn a_priority_out_of_range_blames_the_shared_row() {
    let original = defaults();
    let mut form = form("cafe", &original);
    go_to(&mut form, PRIORITY_ROW);
    press(&mut form, &[KeyCode::Backspace]);
    for c in "1000".chars() {
        press(&mut form, &[KeyCode::Char(c)]);
    }
    assert_eq!(read(&form, &original).unwrap_err().0, PRIORITY_ROW);
}
