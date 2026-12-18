use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::config::{Config, Store};
use sysdeck_panel::PanelView;

use super::*;
use crate::{Setup, model::Module};

fn setup(problem: Option<&str>, store: Option<Store>) -> Setup {
    let mut config = Config::default();
    config.set_enabled("vpn", false);
    Setup {
        modules: vec![
            Module {
                id: "wifi".into(),
                title: "WiFi".into(),
            },
            Module {
                id: "vpn".into(),
                title: "VPN\u{1b}[2J".into(),
            },
        ],
        config,
        store,
        problem: problem.map(str::to_owned),
    }
}

fn screen(panel: &mut SettingsPanel, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(90, height)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

#[test]
fn the_choices_and_the_modules_are_listed_with_their_state() {
    let mut panel = SettingsPanel::new(setup(None, None));
    let text = screen(&mut panel, 30);
    assert!(
        text.contains("Color profile") && text.contains("Icons"),
        "{text}"
    );
    assert!(
        text.contains("Tray in the bar") && text.contains("Right (before the clock)"),
        "{text}"
    );
    assert!(
        text.contains("Badge on tray icons") && text.contains("50 % of the icon"),
        "{text}"
    );
    assert!(text.contains("Modules (a change applies"), "{text}");
    assert!(text.contains("[x] WiFi"), "{text}");
    assert!(
        text.contains("[ ] VPN?[2J"),
        "control characters are not drawn: {text}"
    );
}

#[test]
fn the_file_is_named_and_a_problem_with_it_is_told_instead() {
    let store = Store::at("/home/x/.config/sysdeck/config.toml".into());
    let mut panel = SettingsPanel::new(setup(None, Some(store)));
    assert!(screen(&mut panel, 10).contains("File: /home/x/.config/sysdeck/config.toml"));
    let mut broken = SettingsPanel::new(setup(Some("expected a value"), None));
    let text = screen(&mut broken, 10);
    assert!(
        text.contains("could not be used") && text.contains("expected a value"),
        "{text}"
    );
    let mut homeless = SettingsPanel::new(setup(None, None));
    assert!(screen(&mut homeless, 10).contains("no home folder"));
}

#[test]
fn the_last_change_is_told_at_the_bottom() {
    let mut panel = SettingsPanel::new(setup(None, None));
    panel.notice = Some(("Saved".into(), true));
    let text = screen(&mut panel, 10);
    assert!(text.lines().last().unwrap().contains("Saved"), "{text}");
}

#[test]
fn the_cursor_stays_in_view_when_there_are_more_lines_than_room() {
    let mut panel = SettingsPanel::new(setup(None, None));
    panel.cursor = panel.rows().len() - 1;
    let text = screen(&mut panel, 5);
    assert!(text.contains("[ ] VPN"), "{text}");
}

#[test]
fn every_profile_has_a_name() {
    for profile in sysdeck_panel::palette::Profile::ALL {
        assert!(!profile_name(profile).contains("profile_"));
    }
}

#[test]
fn the_place_and_the_state_of_each_indicator_are_listed() {
    let mut panel = SettingsPanel::new(setup(None, None));
    panel
        .config
        .bar_indicators
        .set(sysdeck_core::bar_indicators::Indicator::Wifi, false);
    let text = screen(&mut panel, 20);
    assert!(text.contains("Indicators in the bar"), "{text}");
    let wifi = text
        .lines()
        .find(|l| l.contains("Indicator: Wi-Fi"))
        .unwrap();
    assert!(wifi.contains("Off"), "{wifi}");
    let sound = text
        .lines()
        .find(|l| l.contains("Indicator: sound"))
        .unwrap();
    assert!(sound.contains("On"), "{sound}");
}

#[test]
fn the_rows_of_the_clipboard_show_their_values() {
    let mut panel = SettingsPanel::new(setup(None, None));
    panel.config.clipboard.shown = Some(15);
    panel.config.clipboard.images = Some(false);
    let text = screen(&mut panel, 30);
    let row = |label: &str| {
        text.lines()
            .find(|l| l.contains(label))
            .unwrap_or("")
            .to_owned()
    };
    assert!(row("Clipboard history").contains("On"), "{text}");
    assert!(row("entries kept").contains("50"), "{text}");
    assert!(row("entries in menu").contains("15"), "{text}");
    assert!(row("keep images").contains("Off"), "{text}");
    assert!(row("paused").contains("Off"), "{text}");
    assert!(row("text limit").contains("1024 KiB"), "{text}");
    assert!(row("image limit").contains("16 MiB"), "{text}");
}
