use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::testing::{entry, loaded, press, run};
use crossterm::event::KeyCode;
use sysdeck_panel::PanelView;

fn screen(panel: &mut LogsPanel, width: u16, height: u16) -> String {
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
fn the_filters_and_the_entries_are_drawn_with_their_time_priority_unit_and_message() {
    let mut panel = loaded(
        vec![
            entry(1, 6, "sshd.service", "Accepted publickey"),
            entry(2, 3, "nginx.service", "worker died"),
        ],
        false,
    );
    let text = screen(&mut panel, 120, 12);
    for wanted in [
        "Priority: info and worse",
        "Unit: any",
        "this boot",
        "Since: 24 hours",
        "times in UTC",
        "following",
        "05-28 20:26:41",
        "info",
        "sshd.service[101]",
        "Accepted publickey",
        "err",
        "worker died",
        "2 of 2",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn the_filters_that_are_set_are_told() {
    let mut panel = loaded(run(1, 2), false);
    panel.filter.unit = Some("sshd.service".into());
    panel.filter.text = Some("refused".into());
    panel.follow = false;
    let text = screen(&mut panel, 160, 6);
    assert!(
        text.contains("Unit: sshd.service") && text.contains("Search: refused"),
        "{text}"
    );
    assert!(!text.contains("following"));
}

#[test]
fn the_start_of_the_journal_the_wait_for_older_entries_and_where_a_search_stopped_are_told() {
    let mut panel = loaded(run(1, 3), true);
    assert!(screen(&mut panel, 120, 8).contains("oldest entry the journal has"));
    panel.loading_older = true;
    assert!(screen(&mut panel, 120, 8).contains("Reading older entries"));
    panel.loading_older = false;
    panel.exhausted = false;
    panel.searched_to = Some(crate::testing::T0);
    assert!(screen(&mut panel, 200, 8).contains("stopped at 2026-05-28"));
}

#[test]
fn nothing_matching_loading_and_a_journal_that_cannot_be_read_are_told() {
    let mut panel = loaded(vec![], true);
    assert!(screen(&mut panel, 100, 6).contains("Nothing in the journal matches"));
    panel.state = State::Loading;
    assert!(screen(&mut panel, 100, 6).contains("Reading the journal"));
    panel.state = State::Failed(Trouble::Unreadable);
    let text = screen(&mut panel, 200, 8);
    assert!(
        text.contains("no journal that this user may read") || text.contains("There is no journal"),
        "{text}"
    );
    assert!(text.contains("systemd-journal"), "{text}");
    panel.state = State::Failed(Trouble::Other("corrupt".into()));
    assert!(screen(&mut panel, 100, 6).contains("corrupt"));
}

#[test]
fn the_detail_shows_every_field_of_the_entry() {
    let mut panel = loaded(vec![entry(1, 4, "sshd.service", "Failed password")], true);
    press(&mut panel, KeyCode::Enter);
    let text = screen(&mut panel, 100, 10);
    for wanted in [
        "2026-05-28",
        "warn",
        "MESSAGE",
        "Failed password",
        "_SYSTEMD_UNIT",
        "sshd.service",
        "Esc closes",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn a_box_is_drawn_over_the_list() {
    let mut panel = loaded(run(1, 3), true);
    press(&mut panel, KeyCode::Char('u'));
    panel.apply(Box::new(crate::job::Message::Units(vec![
        "sshd.service".into(),
    ])));
    let text = screen(&mut panel, 120, 24);
    for wanted in ["any unit", "sshd.service", "Esc closes"] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn the_cursor_stays_in_view_in_a_long_list_and_a_small_terminal_does_not_panic() {
    let mut panel = loaded(run(1, 200), true);
    panel.selected = 0;
    assert!(screen(&mut panel, 120, 10).contains("message 1 "));
    panel.selected = 199;
    assert!(screen(&mut panel, 120, 10).contains("message 200"));
    for (w, h) in [(10, 3), (30, 1), (1, 1), (0, 0)] {
        let _ = screen(&mut panel, w, h);
    }
}
