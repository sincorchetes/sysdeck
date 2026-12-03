use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{
    bus::Command,
    testing::{loaded, press, sent},
};
use crossterm::event::KeyCode;
use sysdeck_panel::PanelView;

fn screen(panel: &mut SystemPanel, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_machine_its_clock_and_its_language_are_drawn() {
    let mut panel = loaded();
    let text = screen(&mut panel, 100, 24);
    for wanted in [
        "NixOS 26.05",
        "Linux 6.18.63",
        "tank",
        "Europe/Madrid",
        "2026-05-28 20:26:40 UTC",
        "on, in sync",
        "en_US.UTF-8",
        "Keyboard (console)",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn a_name_that_is_not_saved_says_so() {
    let mut panel = loaded();
    if let sysdeck_panel::Load::Ready(s) = &mut panel.status {
        s.host.as_mut().unwrap().static_name.clear();
    }
    assert!(screen(&mut panel, 100, 24).contains("not saved"));
}

#[test]
fn a_declarative_machine_is_told_it_may_refuse() {
    let mut panel = loaded();
    assert!(!screen(&mut panel, 100, 24).contains("declaratively"));
    if let sysdeck_panel::Load::Ready(s) = &mut panel.status {
        s.declarative = true;
    }
    assert!(screen(&mut panel, 120, 24).contains("declaratively"));
}

#[test]
fn a_service_that_does_not_answer_is_told_in_its_place() {
    let mut panel = loaded();
    if let sysdeck_panel::Load::Ready(s) = &mut panel.status {
        s.time = None;
    }
    assert!(screen(&mut panel, 100, 24).contains("systemd-timedated does not answer"));
}

#[test]
fn the_state_before_and_after_is_told() {
    let mut panel = SystemPanel::new();
    assert!(screen(&mut panel, 80, 6).contains("Reading the system"));
    panel.status = sysdeck_panel::Load::Failed("no bus".into());
    assert!(screen(&mut panel, 80, 6).contains("no bus"));
}

#[test]
fn a_notice_and_work_in_progress_are_told_at_the_bottom() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Char('r'));
    let _ = sent(&mut panel);
    assert!(screen(&mut panel, 100, 24).contains("Working..."));
    panel.pending = 0;
    panel.notice = Some("nope".into());
    assert!(screen(&mut panel, 100, 24).contains("nope"));
    let _ = Command::Refresh;
}

#[test]
fn the_box_is_drawn_over_the_panel() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Enter);
    assert!(screen(&mut panel, 100, 24).contains("Name of the machine"));
}

#[test]
fn the_place_of_each_row_is_kept_for_the_clicks() {
    let mut panel = loaded();
    let _ = screen(&mut panel, 100, 24);
    assert_eq!(panel.hits.len(), Row::ALL.len());
    let ys: Vec<u16> = panel.hits.iter().map(|(y, _)| *y).collect();
    assert!(ys.windows(2).all(|w| w[0] < w[1]));
}
