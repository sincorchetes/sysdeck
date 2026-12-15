use std::fs;

use sysdeck_core::bar_tray::TrayPosition;
use sysdeck_core::config::Store;

use super::*;

fn module(id: &str) -> Module {
    Module {
        id: id.into(),
        title: id.to_uppercase(),
    }
}

fn setup(store: Option<Store>) -> Setup {
    Setup {
        modules: vec![module("wifi"), module("vpn")],
        config: Config::default(),
        store,
        problem: None,
    }
}

fn scratch(name: &str) -> Store {
    let dir = std::env::temp_dir().join(format!("sysdeck-settings-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    Store::at(dir.join("config.toml"))
}

fn press(panel: &mut SettingsPanel, code: KeyCode) -> Vec<Job> {
    panel.handle_key(code, Focus::Work)
}

/// Runs a job and gives the panel what it says.
async fn finish(panel: &mut SettingsPanel, job: Job) {
    let (tx, mut rx) = tokio::sync::mpsc::channel(4);
    job.into_future(tx).await;
    while let Ok(update) = rx.try_recv() {
        panel.apply(update.message);
    }
}

#[test]
fn the_cursor_goes_through_the_choices_and_the_modules_and_stops_at_both_ends() {
    let mut panel = SettingsPanel::new(setup(None));
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.cursor, 0);
    for _ in 0..20 {
        press(&mut panel, KeyCode::Down);
    }
    let last = panel.rows().len() - 1;
    assert_eq!(panel.cursor, last);
    press(&mut panel, KeyCode::Home);
    assert_eq!(panel.cursor, 0);
    press(&mut panel, KeyCode::End);
    assert_eq!(panel.cursor, last);
}

#[test]
fn keys_from_the_module_list_do_nothing() {
    let mut panel = SettingsPanel::new(setup(None));
    assert!(panel.handle_key(KeyCode::Enter, Focus::Sidebar).is_empty());
}

#[test]
fn without_a_place_to_keep_them_a_change_still_applies_but_says_it_is_not_remembered() {
    let mut panel = SettingsPanel::new(setup(None));
    let before = panel.ascii_icons;
    press(&mut panel, KeyCode::Down);
    assert!(press(&mut panel, KeyCode::Enter).is_empty());
    assert_ne!(panel.ascii_icons, before);
    let (text, good) = panel.notice.clone().unwrap();
    assert!(!good && text.contains("not remembered"), "{text}");
    look::use_ascii_icons(before);
}

#[tokio::test]
async fn a_module_is_turned_off_and_on_in_the_file_and_the_panel_says_when_it_applies() {
    let store = scratch("modules");
    let mut panel = SettingsPanel::new(setup(Some(store.clone())));
    press(&mut panel, KeyCode::End);
    let job = press(&mut panel, KeyCode::Char(' ')).remove(0);
    assert!(!panel.config.is_enabled("vpn"));
    assert!(panel.notice.clone().unwrap().0.contains("next time"));
    finish(&mut panel, job).await;
    assert_eq!(store.load().config.disabled, ["vpn"]);
    assert_eq!(panel.notice.clone().unwrap().0, "Saved");
    let job = press(&mut panel, KeyCode::Enter).remove(0);
    finish(&mut panel, job).await;
    assert!(store.load().config.disabled.is_empty());
    let _ = fs::remove_dir_all(store.path().parent().unwrap());
}

#[tokio::test]
async fn the_color_profile_changes_at_once_goes_round_and_is_written() {
    let store = scratch("profile");
    let mut panel = SettingsPanel::new(setup(Some(store.clone())));
    let first = panel.profile;
    let job = press(&mut panel, KeyCode::Enter).remove(0);
    assert_ne!(panel.profile, first);
    assert_eq!(palette::profile(), panel.profile);
    finish(&mut panel, job).await;
    assert_eq!(
        store.load().config.profile.as_deref(),
        Some(panel.profile.key())
    );
    palette::use_profile(first);
    let _ = fs::remove_dir_all(store.path().parent().unwrap());
}

#[tokio::test]
async fn the_place_of_the_tray_goes_round_and_is_written_for_the_bar_to_follow() {
    let store = scratch("tray-place");
    let mut panel = SettingsPanel::new(setup(Some(store.clone())));
    for _ in 0..2 {
        press(&mut panel, KeyCode::Down);
    }
    assert_eq!(panel.config.bar_tray.position(), TrayPosition::Right);
    let mut seen = Vec::new();
    for _ in 0..3 {
        let job = press(&mut panel, KeyCode::Enter).remove(0);
        seen.push(panel.config.bar_tray.position());
        finish(&mut panel, job).await;
    }
    assert_eq!(
        seen,
        [
            TrayPosition::Left,
            TrayPosition::Center,
            TrayPosition::Right
        ]
    );
    assert_eq!(store.load().config.bar_tray.position(), TrayPosition::Right);
    assert_eq!(panel.notice.clone().unwrap().0, "Saved");
    let _ = fs::remove_dir_all(store.path().parent().unwrap());
}

#[tokio::test]
async fn the_size_of_the_badges_goes_up_by_steps_and_is_written() {
    let store = scratch("tray-badge");
    let mut panel = SettingsPanel::new(setup(Some(store.clone())));
    for _ in 0..3 {
        press(&mut panel, KeyCode::Down);
    }
    let mut seen = Vec::new();
    for _ in 0..4 {
        let job = press(&mut panel, KeyCode::Char(' ')).remove(0);
        seen.push(panel.config.bar_tray.overlay());
        finish(&mut panel, job).await;
    }
    // From the half it starts at, to the end of the steps and round again.
    assert_eq!(seen, [65, 80, 100, 20]);
    assert_eq!(store.load().config.bar_tray.overlay(), 20);
    let _ = fs::remove_dir_all(store.path().parent().unwrap());
}

#[tokio::test]
async fn a_file_that_cannot_be_written_is_told() {
    let store = Store::at("/proc/sysdeck-cannot/config.toml".into());
    let mut panel = SettingsPanel::new(setup(Some(store)));
    press(&mut panel, KeyCode::End);
    let job = press(&mut panel, KeyCode::Enter).remove(0);
    finish(&mut panel, job).await;
    let (text, good) = panel.notice.clone().unwrap();
    assert!(!good && text.starts_with("It could not be saved"), "{text}");
}

#[test]
fn a_click_on_a_module_line_changes_it_and_one_on_the_title_does_nothing() {
    let mut panel = SettingsPanel::new(setup(None));
    panel.area = Rect::new(10, 5, 60, 20);
    let click = |row: u16| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 12,
        row,
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    let first = crate::model::lines_before_modules();
    let line = |at: usize| click(5 + u16::try_from(at).unwrap());
    panel.handle_mouse(line(first - 1));
    assert!(panel.config.is_enabled("wifi"), "the title of the modules");
    panel.handle_mouse(line(first));
    assert!(!panel.config.is_enabled("wifi"));
    assert_eq!(panel.cursor, first - 1);
    panel.handle_mouse(click(40));
    assert_eq!(panel.cursor, first - 1, "outside the lines");
}

#[test]
fn the_wheel_moves_the_cursor() {
    let mut panel = SettingsPanel::new(setup(None));
    let wheel = |kind| MouseEvent {
        kind,
        column: 1,
        row: 1,
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    panel.handle_mouse(wheel(MouseEventKind::ScrollDown));
    assert_eq!(panel.cursor, 1);
    panel.handle_mouse(wheel(MouseEventKind::ScrollUp));
    assert_eq!(panel.cursor, 0);
}

#[test]
fn what_is_not_for_the_panel_is_ignored() {
    let mut panel = SettingsPanel::new(setup(None));
    panel.apply(Box::new(7_u8));
    assert!(panel.notice.is_none());
}

#[test]
fn enter_on_an_indicator_turns_it_off_and_on_again() {
    use sysdeck_core::bar_indicators::Indicator;
    let mut panel = SettingsPanel::new(setup(None));
    panel.cursor = Row::all(0)
        .iter()
        .position(|row| *row == Row::Indicator(Indicator::Wifi))
        .unwrap();
    press(&mut panel, KeyCode::Enter);
    assert!(!panel.config.bar_indicators.is_on(Indicator::Wifi));
    assert!(panel.config.bar_indicators.is_on(Indicator::Sound));
    press(&mut panel, KeyCode::Enter);
    assert!(panel.config.bar_indicators.is_on(Indicator::Wifi));
}
