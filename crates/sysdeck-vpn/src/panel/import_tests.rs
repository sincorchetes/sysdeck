//! The key that makes a VPN out of a file.

use super::{
    tests::{press, sent, unopened},
    *,
};
use crate::{model::tests::vpn, nm::Report};

fn type_in(panel: &mut VpnPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

#[test]
fn i_asks_where_the_file_is_and_takes_over_the_keys() {
    let mut panel = unopened(vec![vpn("work", VpnState::Connected)]);
    press(&mut panel, KeyCode::Char('i'));
    assert!(panel.importing.is_some() && panel.captures_text());
    type_in(&mut panel, "xde");
    assert!(
        panel.deleting.is_none() && panel.editor.is_none(),
        "typed, not obeyed"
    );
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn the_path_goes_to_the_job_which_reads_it_and_the_box_closes() {
    let mut panel = unopened(vec![]);
    press(&mut panel, KeyCode::Char('i'));
    type_in(&mut panel, "~/work.conf");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.importing.is_none() && !panel.captures_text());
    assert_eq!(
        sent(&mut panel),
        [Command::Import {
            path: "~/work.conf".into(),
            keep: false
        }]
    );
    assert_eq!(panel.pending, 1);
}

#[test]
fn escape_closes_the_box_and_sends_nothing() {
    let mut panel = unopened(vec![]);
    press(&mut panel, KeyCode::Char('i'));
    type_in(&mut panel, "x");
    press(&mut panel, KeyCode::Esc);
    assert!(panel.importing.is_none());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn a_vpn_that_was_made_gets_the_cursor_and_is_said() {
    let mut panel = unopened(vec![
        vpn("a", VpnState::Connected),
        vpn("b", VpnState::Inactive),
    ]);
    panel.pending = 1;
    let report = Report {
        profile: "/p/b".into(),
        name: "b".into(),
        ignored: vec![],
    };
    panel.apply(Box::new(Message::Imported(Ok(report))));
    assert_eq!(panel.pending, 0);
    assert_eq!(panel.current().unwrap().name, "b");
    assert_eq!(panel.info.as_deref(), Some("Imported b."));
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.info, None, "the next key clears it");
}

#[test]
fn what_was_left_out_is_said_too() {
    let mut panel = unopened(vec![]);
    let report = Report {
        profile: "/p/b".into(),
        name: "b".into(),
        ignored: vec!["table".into(), "fwmark".into()],
    };
    panel.apply(Box::new(Message::Imported(Ok(report))));
    assert_eq!(
        panel.info.as_deref(),
        Some("Imported b. Left out: table, fwmark.")
    );
}

#[test]
fn a_file_that_could_not_be_used_leaves_a_notice() {
    let mut panel = unopened(vec![]);
    panel.pending = 1;
    panel.apply(Box::new(Message::Imported(Err("no such file".into()))));
    assert_eq!(
        (panel.pending, panel.notice.as_deref()),
        (0, Some("no such file"))
    );
    assert_eq!(panel.info, None);
}

#[test]
fn the_box_and_the_good_news_are_drawn() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut panel = unopened(vec![vpn("work", VpnState::Connected)]);
    press(&mut panel, KeyCode::Char('i'));
    let render = |panel: &mut VpnPanel| {
        let mut terminal = Terminal::new(TestBackend::new(100, 14)).unwrap();
        terminal.draw(|f| panel.draw(f, f.area())).unwrap();
        let buffer = terminal.backend().buffer();
        (0..14)
            .flat_map(|y| (0..100).map(move |x| (x, y)))
            .map(|(x, y)| buffer[(x, y)].symbol().to_owned())
            .collect::<String>()
    };
    assert!(render(&mut panel).contains("Import a VPN"));
    press(&mut panel, KeyCode::Esc);
    panel.info = Some("Imported work.".into());
    assert!(render(&mut panel).contains("Imported work."));
}
