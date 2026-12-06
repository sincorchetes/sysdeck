use std::sync::Arc;

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    job::tests_support::Fake,
    model::{Card, Device, NORM, Profile, Stream, Target},
    sound::Trouble,
};

fn device(index: u32, output: bool, label: &str, percent: u32, default: bool) -> Device {
    Device {
        index,
        id: format!("dev{index}"),
        label: label.into(),
        output,
        volume: vec![NORM * percent / 100; 2],
        muted: false,
        default,
        port: None,
    }
}

fn snapshot() -> Snapshot {
    Snapshot {
        server: "PulseAudio (on PipeWire 1.6)".into(),
        devices: vec![
            device(1, true, "Speakers", 73, true),
            device(2, true, "Headphones", 40, false),
            device(3, false, "Microphone", 60, true),
        ],
        streams: vec![Stream {
            index: 9,
            app: "Firefox".into(),
            label: "Playback".into(),
            volume: vec![NORM, NORM],
            muted: false,
            corked: false,
        }],
        cards: vec![Card {
            index: 5,
            label: "Built-in Audio".into(),
            profiles: vec![
                Profile {
                    name: "off".into(),
                    label: "Off".into(),
                    available: true,
                },
                Profile {
                    name: "stereo".into(),
                    label: "Stereo".into(),
                    available: true,
                },
            ],
            active: Some("off".into()),
        }],
    }
}

pub(super) fn panel() -> AudioPanel {
    let mut panel = AudioPanel::with(Arc::new(Fake::default()));
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot()))));
    panel
}

fn press(panel: &mut AudioPanel, c: char) {
    assert!(panel.handle_key(KeyCode::Char(c), Focus::Work).is_empty());
}

fn key(panel: &mut AudioPanel, code: KeyCode) {
    panel.handle_key(code, Focus::Work);
}

fn sent(panel: &mut AudioPanel) -> Vec<Action> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

fn screen(panel: &mut AudioPanel) -> String {
    let mut terminal = Terminal::new(TestBackend::new(110, 24)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

fn volume_of(action: &Action) -> u32 {
    match action {
        Action::Volume { raw, .. } => percent(raw),
        other => panic!("not a volume: {other:?}"),
    }
}

use crate::model::percent;

#[test]
fn the_list_is_outputs_inputs_applications_and_cards_in_that_order() {
    let panel = panel();
    let keys: Vec<Key> = panel.rows().iter().map(Row::key).collect();
    assert_eq!(
        keys,
        [
            Key::Output(1),
            Key::Output(2),
            Key::Input(3),
            Key::Stream(9),
            Key::Card(5)
        ]
    );
}

#[test]
fn the_cursor_stays_on_what_it_was_on_when_the_list_changes() {
    let mut panel = panel();
    press(&mut panel, 'j');
    assert_eq!(panel.selected, Some(Key::Output(2)));
    let mut changed = snapshot();
    changed.devices.insert(0, device(7, true, "New", 10, false));
    panel.apply(Box::new(Message::Snapshot(Ok(changed))));
    assert_eq!(panel.cursor(), 2, "still on the headphones");
    let mut gone = snapshot();
    gone.devices.remove(1);
    panel.apply(Box::new(Message::Snapshot(Ok(gone))));
    assert_eq!(panel.cursor(), 0, "its row is gone: the first");
}

#[test]
fn volume_goes_up_and_down_to_the_next_multiple_of_five() {
    let mut panel = panel();
    press(&mut panel, '+');
    press(&mut panel, '-');
    press(&mut panel, '-');
    let levels: Vec<u32> = sent(&mut panel).iter().map(volume_of).collect();
    assert_eq!(
        levels,
        [75, 70, 65],
        "from 73: up to 75, then down by fives"
    );
}

#[test]
fn the_new_volume_shows_at_once() {
    let mut panel = panel();
    press(&mut panel, '=');
    assert!(screen(&mut panel).contains(" 75%"));
}

#[test]
fn volume_never_goes_below_zero_or_above_the_loudest() {
    let mut panel = panel();
    let mut levels = vec![];
    for c in ['+'; 40].into_iter().chain(['-'; 40]) {
        press(&mut panel, c);
        levels.extend(sent(&mut panel).iter().map(volume_of));
    }
    assert_eq!(levels.iter().max(), Some(&150));
    assert_eq!(levels.iter().min(), Some(&0));
}

#[test]
fn a_full_queue_says_so_and_changes_nothing_on_screen() {
    let mut panel = panel();
    for _ in 0..QUEUED + 1 {
        press(&mut panel, 'm');
    }
    assert_eq!(
        panel.notice.as_ref().map(|n| n.0.as_str()),
        Some("Too many requests at once; wait a moment.")
    );
}

#[test]
fn the_digits_set_a_level_and_zero_is_one_hundred() {
    let mut panel = panel();
    press(&mut panel, '5');
    press(&mut panel, '0');
    let levels: Vec<u32> = sent(&mut panel).iter().map(volume_of).collect();
    assert_eq!(levels, [50, 100]);
}

#[test]
fn mute_toggles_for_an_output_and_an_application() {
    let mut panel = panel();
    press(&mut panel, 'm');
    assert_eq!(
        sent(&mut panel),
        [Action::Mute {
            target: Target::Output(1),
            muted: true
        }]
    );
    assert!(screen(&mut panel).contains("muted"));
    press(&mut panel, 'm');
    assert!(matches!(
        sent(&mut panel)[..],
        [Action::Mute { muted: false, .. }]
    ));
    for _ in 0..3 {
        press(&mut panel, 'j');
    }
    press(&mut panel, 'm');
    assert_eq!(
        sent(&mut panel),
        [Action::Mute {
            target: Target::Stream(9),
            muted: true
        }]
    );
}

#[test]
fn enter_makes_a_device_the_default_and_does_nothing_on_the_rest() {
    let mut panel = panel();
    press(&mut panel, 'j');
    key(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Action::Default {
            output: true,
            id: "dev2".into()
        }]
    );
    for _ in 0..2 {
        press(&mut panel, 'j');
    }
    key(&mut panel, KeyCode::Enter);
    press(&mut panel, 'j');
    key(&mut panel, KeyCode::Enter);
    press(&mut panel, '+');
    assert!(sent(&mut panel).is_empty(), "an application and a card");
}

#[test]
fn changing_a_profile_asks_first_and_only_a_yes_does_it() {
    let mut panel = panel();
    key(&mut panel, KeyCode::End);
    press(&mut panel, 'p');
    assert!(panel.captures_text());
    assert!(screen(&mut panel).contains("Change Built-in Audio to Stereo"));
    press(&mut panel, 'n');
    assert!(sent(&mut panel).is_empty() && !panel.captures_text());
    press(&mut panel, 'p');
    press(&mut panel, 'y');
    assert_eq!(
        sent(&mut panel),
        [Action::Profile {
            card: 5,
            profile: "stereo".into()
        }]
    );
}

#[test]
fn a_card_with_nothing_else_to_use_says_so() {
    let mut panel = panel();
    let mut only = snapshot();
    only.cards[0].profiles.truncate(1);
    panel.apply(Box::new(Message::Snapshot(Ok(only))));
    key(&mut panel, KeyCode::End);
    press(&mut panel, 'p');
    assert!(!panel.captures_text());
    assert_eq!(
        panel.notice.as_ref().map(|n| n.0.as_str()),
        Some("This card has no other profile to use")
    );
}

#[test]
fn every_section_the_default_and_the_levels_are_drawn() {
    let mut panel = panel();
    let text = screen(&mut panel);
    for wanted in [
        "Outputs",
        "Inputs",
        "Applications",
        "Cards",
        "Speakers",
        " 73%",
        "Microphone",
        "Firefox",
        "Built-in Audio",
        "profile: Off",
        "PipeWire 1.6",
        "\u{25cf}",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn no_server_and_a_refused_change_are_told() {
    let mut panel = panel();
    panel.apply(Box::new(Message::Done(Err(Trouble::Other(
        "refused".into(),
    )))));
    assert!(screen(&mut panel).contains("The sound server said: refused"));
    panel.apply(Box::new(Message::Snapshot(Err(Trouble::NoServer))));
    assert!(screen(&mut panel).contains("pipewire-pulse"));
}

#[test]
fn keys_do_nothing_while_the_list_has_the_sidebar_focus_or_is_empty() {
    let mut panel = AudioPanel::with(Arc::new(Fake::default()));
    assert!(
        panel
            .handle_key(KeyCode::Char('+'), Focus::Sidebar)
            .is_empty()
    );
    press(&mut panel, '+');
    key(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty());
}
