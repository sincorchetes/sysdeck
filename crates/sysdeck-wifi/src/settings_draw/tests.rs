use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::wifi_settings::WifiSettings;

use super::*;

fn screen(form: &SettingsForm, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(form, f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn form() -> SettingsForm {
    let settings = WifiSettings {
        autoconnect: true,
        priority: 10,
        metered: Metered::Unknown,
        mac: MacMode::Random,
        bssid: String::new(),
        band: Band::A,
        power_save: PowerSave::Default,
    };
    SettingsForm::new("cafe".into(), &settings)
}

#[test]
fn the_box_lists_every_setting_with_its_value_and_the_keys() {
    let text = screen(&form(), 100, 14);
    for part in [
        "Settings of cafe",
        "Connect automatically",
        "Priority",
        "10",
        "Metered",
        "Hardware address",
        "random",
        "Access point",
        "Band",
        "5 GHz",
        "Power saving",
        "Enter: save",
    ] {
        assert!(text.contains(part), "{part}:\n{text}");
    }
}

#[test]
fn an_empty_access_point_says_any_until_it_is_typed_in() {
    let mut form = form();
    assert!(screen(&form, 100, 14).contains("any"));
    for _ in 0..4 {
        form.handle_key(KeyCode::Tab);
    }
    form.handle_key(KeyCode::Char('a'));
    assert!(screen(&form, 100, 14).contains("a_"));
}

#[test]
fn the_question_and_a_refusal_replace_the_keys() {
    let mut form = form();
    form.handle_key(KeyCode::Enter);
    let text = screen(&form, 100, 14);
    assert!(text.contains("y: yes") && !text.contains("Enter: save"));
    form.handle_key(KeyCode::Char('n'));
    form.handle_key(KeyCode::Tab);
    for _ in 0..3 {
        form.handle_key(KeyCode::Char('9'));
    }
    form.handle_key(KeyCode::Enter);
    assert!(screen(&form, 100, 14).contains("-999 to 999"));
}

#[test]
fn a_hand_set_address_never_brings_control_characters_to_the_screen() {
    let settings = WifiSettings {
        autoconnect: true,
        priority: 0,
        metered: Metered::Unknown,
        mac: MacMode::Fixed("00:11:\u{1b}[31m".into()),
        bssid: String::new(),
        band: Band::Any,
        power_save: PowerSave::Default,
    };
    let form = SettingsForm::new("x".into(), &settings);
    assert!(!screen(&form, 100, 14).contains('\u{1b}'));
}

#[test]
fn the_box_fits_a_small_area() {
    assert!(screen(&form(), 30, 6).contains("cafe"));
}
