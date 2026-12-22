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
    let text = screen(&mut panel, 60);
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

fn wallpaper_text(panel: &mut SettingsPanel) -> impl Fn(&str) -> String + use<> {
    let text = screen(panel, 60);
    move |label: &str| {
        text.lines()
            .find(|l| l.contains(label))
            .unwrap_or("")
            .to_owned()
    }
}

#[test]
fn the_rows_of_the_wallpaper_show_what_is_chosen_and_what_is_not() {
    let mut panel = SettingsPanel::new(setup(None, None));
    let row = wallpaper_text(&mut panel);
    assert!(row("Wallpaper  ").contains("Color of the profile"));
    assert!(row("Wallpaper: gradient  ").contains("Dusk"));
    assert!(row("gradient shape").contains("Linear"));
    assert!(row("gradient goes").contains("Top to bottom"));
    assert!(row("first color").contains("Base"));
    assert!(row("second color").contains("Surface"));
    assert!(row("third color").contains("Accent"));
    assert!(row("Wallpaper: theme").contains("Aurora"));
    assert!(row("picture fit").contains("Fill (crops)"));
    assert!(row("picture file").contains("none"));

    let w = &mut panel.config.wallpaper;
    w.kind = Some("image".into());
    w.shape = Some("radial".into());
    w.colors = Some(vec!["good".into(), "bad".into()]);
    w.theme = Some("rings".into());
    w.fit = Some("tile".into());
    w.image = Some("/p/a\u{1b}.png".into());
    let row = wallpaper_text(&mut panel);
    assert!(row("Wallpaper  ").contains("Picture"));
    assert!(row("Wallpaper: gradient  ").contains("Custom"));
    assert!(row("gradient shape").contains("Radial"));
    assert!(row("first color").contains("Good"));
    assert!(row("second color").contains("Bad"));
    assert!(row("third color").contains("none"));
    assert!(row("Wallpaper: theme").contains("Rings"));
    assert!(row("picture fit").contains("Tile"));
    let file = row("picture file");
    assert!(
        file.contains("/p/a?.png"),
        "control characters are not drawn: {file}"
    );
}

#[test]
fn every_name_of_the_wallpaper_is_in_the_catalog() {
    use sysdeck_core::wallpaper::{Direction, Fit, Kind, Role, Shape, Theme};
    // A name that is missing is drawn as its key, which has an underscore.
    let mut panel = SettingsPanel::new(setup(None, None));
    let missing = |panel: &mut SettingsPanel| {
        let text = screen(panel, 60);
        let unknown = text
            .lines()
            .find(|l| l.contains("Wallpaper") && l.contains('_'));
        assert!(unknown.is_none(), "{unknown:?}");
    };
    for kind in Kind::ALL {
        panel.config.wallpaper.kind = Some(kind.key().into());
        missing(&mut panel);
    }
    for shape in Shape::ALL {
        panel.config.wallpaper.shape = Some(shape.key().into());
        missing(&mut panel);
    }
    for direction in Direction::ALL {
        panel.config.wallpaper.direction = Some(direction.key().into());
        missing(&mut panel);
    }
    for theme in Theme::ALL {
        panel.config.wallpaper.theme = Some(theme.key().into());
        missing(&mut panel);
    }
    for fit in Fit::ALL {
        panel.config.wallpaper.fit = Some(fit.key().into());
        missing(&mut panel);
    }
    for role in Role::ALL {
        panel.config.wallpaper.colors = Some(vec![role.key().into(), role.key().into()]);
        missing(&mut panel);
    }
    for preset in sysdeck_core::wallpaper::PRESETS.iter() {
        panel.config.wallpaper.shape = Some(preset.shape.key().into());
        panel.config.wallpaper.direction = Some(preset.direction.key().into());
        panel.config.wallpaper.colors =
            Some(preset.colors.iter().map(|r| r.key().into()).collect());
        let text = screen(&mut panel, 60);
        assert!(!text.contains("preset_"), "{}", preset.key);
        assert!(!text.contains("Custom"), "{}", preset.key);
    }
}

#[test]
fn the_path_that_is_being_typed_is_shown_with_its_end_marked() {
    let mut panel = SettingsPanel::new(setup(None, None));
    panel.typing = Some(crate::panel::Typing::starting_with("/p/ty"));
    let text = screen(&mut panel, 60);
    let file = text.lines().find(|l| l.contains("picture file")).unwrap();
    assert!(file.contains("/p/ty\u{2581}"), "{file}");
}

#[test]
fn the_row_of_printing_shows_whether_the_names_are_told() {
    let mut panel = SettingsPanel::new(setup(None, None));
    let text = screen(&mut panel, 40);
    let row = |text: &str| {
        text.lines()
            .find(|l| l.contains("document names"))
            .unwrap_or("")
            .to_owned()
    };
    assert!(row(&text).contains("Off"), "{text}");
    panel.config.printing.show_titles = Some(true);
    let text = screen(&mut panel, 40);
    assert!(row(&text).contains("On"), "{text}");
}

#[test]
fn the_rows_of_the_backups_show_whether_trouble_and_success_are_told() {
    let mut panel = SettingsPanel::new(setup(None, None));
    let row = |text: &str, what: &str| {
        text.lines()
            .find(|l| l.contains(what))
            .unwrap_or("")
            .to_owned()
    };
    let text = screen(&mut panel, 44);
    assert!(row(&text, "fails or is late").contains("On"), "{text}");
    assert!(row(&text, "ends well").contains("Off"), "{text}");
    panel.config.backup_notices.trouble = Some(false);
    panel.config.backup_notices.success = Some(true);
    let text = screen(&mut panel, 44);
    assert!(row(&text, "fails or is late").contains("Off"), "{text}");
    assert!(row(&text, "ends well").contains("On"), "{text}");
    assert!(
        text.contains("Indicator: backups"),
        "the indicator has its row: {text}"
    );
}
