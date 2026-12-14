use super::*;
use crate::{
    model::Subsystem,
    testing::{keyboard, loaded, press, screen, sent},
};

fn set(device: &Device, value: u32) -> Command {
    Command::Set {
        subsystem: device.subsystem,
        name: device.name.clone(),
        value,
    }
}

#[test]
fn nothing_is_read_until_the_panel_is_opened_and_then_once() {
    let mut panel = DisplayPanel::new();
    assert!(matches!(panel.status, Load::Idle));
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
    assert!(matches!(panel.status, Load::Loading));
    panel.apply(Box::new(Message::Unavailable("no bus".into())));
    assert!(matches!(panel.status, Load::Failed(_)));
}

#[test]
fn plus_and_minus_step_the_light_under_the_cursor_and_show_it_at_once() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Char('+'));
    assert_eq!(sent(&mut panel), [set(&screen(), 52800)]);
    assert_eq!(
        panel.devices()[0].value,
        52800,
        "shown before logind answers"
    );
    press(&mut panel, KeyCode::Char('-'));
    press(&mut panel, KeyCode::Char('-'));
    assert_eq!(
        sent(&mut panel),
        [set(&screen(), 48000), set(&screen(), 43200)]
    );
}

#[test]
fn the_cursor_picks_the_light_and_a_small_range_moves_one_level() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.selected, 1, "there are two");
    press(&mut panel, KeyCode::Char('+'));
    assert_eq!(sent(&mut panel), [set(&keyboard(), 2)]);
    press(&mut panel, KeyCode::Char('k'));
    assert_eq!(panel.selected, 0);
}

#[test]
fn a_digit_sets_a_tenth_and_m_and_zero_go_to_the_ends_but_never_off_for_a_screen() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Char('3'));
    press(&mut panel, KeyCode::Char('m'));
    press(&mut panel, KeyCode::Char('0'));
    assert_eq!(
        sent(&mut panel),
        [
            set(&screen(), 28800),
            set(&screen(), 96000),
            set(&screen(), 960)
        ]
    );
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('0'));
    assert_eq!(
        sent(&mut panel),
        [set(&keyboard(), 0)],
        "a keyboard may be turned off"
    );
}

#[test]
fn a_key_that_changes_nothing_sends_nothing() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Char('m'));
    sent(&mut panel);
    press(&mut panel, KeyCode::Char('+'));
    assert!(sent(&mut panel).is_empty(), "already at the top");
    assert_eq!(panel.pending, 1);
}

#[test]
fn the_wheel_makes_it_brighter_or_dimmer() {
    let mut panel = loaded();
    let wheel = |kind| MouseEvent {
        kind,
        column: 0,
        row: 0,
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    panel.handle_mouse(wheel(MouseEventKind::ScrollUp));
    panel.handle_mouse(wheel(MouseEventKind::ScrollDown));
    assert_eq!(
        sent(&mut panel),
        [set(&screen(), 52800), set(&screen(), 48000)]
    );
}

#[test]
fn an_answer_clears_what_is_pending_and_a_failure_is_told_and_the_next_reading_is_the_truth() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Char('+'));
    panel.apply(Box::new(Message::Done(Err("Session is not active".into()))));
    assert_eq!(panel.pending, 0);
    assert!(panel.notice.as_deref().unwrap().contains("not active"));
    panel.apply(Box::new(Message::Devices(vec![screen()])));
    assert_eq!(panel.devices()[0].value, 48000);
}

#[test]
fn a_reading_with_fewer_lights_brings_the_cursor_back_and_none_changes_nothing() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Char('j'));
    panel.apply(Box::new(Message::Devices(vec![screen()])));
    assert_eq!(panel.selected, 0);
    panel.apply(Box::new(Message::Devices(vec![])));
    press(&mut panel, KeyCode::Char('+'));
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn r_asks_to_read_again_and_keys_on_the_sidebar_and_foreign_messages_are_ignored() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Char('r'));
    assert_eq!(sent(&mut panel), [Command::Refresh]);
    assert!(
        panel
            .handle_key(KeyCode::Char('+'), Focus::Sidebar)
            .is_empty()
    );
    assert!(sent(&mut panel).is_empty());
    panel.apply(Box::new(7_u8));
    assert_eq!(panel.devices().len(), 2);
    assert_eq!(panel.devices()[0].subsystem, Subsystem::Backlight);
}

#[test]
fn the_help_lists_the_keys() {
    let keys: Vec<_> = loaded()
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    assert!(keys.iter().any(|k| k == "+ / -"));
    assert!(keys.iter().any(|k| k == "r"));
}

#[test]
fn on_a_declarative_machine_the_panel_says_why_it_has_nothing_to_configure() {
    let mut panel = loaded();
    panel.declarative = true;
    assert_eq!(panel.nixos(), None);
    let note = panel.nixos_note().expect("a reason");
    assert!(note.contains("systemd keeps the brightness"), "{note}");
    panel.declarative = false;
    assert_eq!(panel.nixos_note(), None, "only where it is about NixOS");
    let mut empty = DisplayPanel::new();
    empty.declarative = true;
    assert_eq!(empty.nixos_note(), None, "no light, nothing to say");
}

#[test]
fn enter_on_a_monitor_opens_its_form_below_the_lights() {
    use crate::screens::{job::Message, testing::desk_screen};

    let mut panel = DisplayPanel::new();
    panel.apply(Box::new(Message::Screens(vec![desk_screen()])));
    assert_eq!(panel.monitor(), Some(0));
    panel.handle_key(KeyCode::Enter, Focus::Work);
    assert!(panel.captures_text());
    panel.handle_key(KeyCode::Esc, Focus::Work);
    assert!(!panel.captures_text());
}

fn with_color_in(folder: &crate::color::form::tests::Folder) -> DisplayPanel {
    let mut panel = loaded();
    panel.color = crate::color::Color::at(Some(folder.0.join("color")));
    panel
}

#[test]
fn c_opens_the_color_and_it_takes_every_key_until_it_is_closed() {
    let folder = crate::color::form::tests::Folder::new();
    let mut panel = with_color_in(&folder);
    assert!(!panel.captures_text());
    press(&mut panel, KeyCode::Char('c'));
    assert!(panel.captures_text());
    // The keys of the lights do not reach them while the form is open.
    press(&mut panel, KeyCode::Char('+'));
    press(&mut panel, KeyCode::Char('j'));
    assert!(sent(&mut panel).is_empty());
    assert_eq!(panel.selected, 0);
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text());
    press(&mut panel, KeyCode::Char('+'));
    assert_eq!(sent(&mut panel).len(), 1);
}

#[test]
fn the_color_is_asked_for_once_per_monitor_there_is() {
    let folder = crate::color::form::tests::Folder::new();
    let mut panel = with_color_in(&folder);
    assert_eq!(panel.monitor_names(), Vec::<String>::new());
    press(&mut panel, KeyCode::Char('c'));
    assert!(panel.color.is_open());
}

#[test]
fn the_help_lists_the_key_of_the_color() {
    let panel = DisplayPanel::new();
    let keys: Vec<String> = panel
        .shortcuts()
        .iter()
        .flat_map(|group| group.shortcuts.iter().map(|s| s.keys.clone()))
        .collect();
    assert!(keys.iter().any(|key| key == "c"), "{keys:?}");
}
