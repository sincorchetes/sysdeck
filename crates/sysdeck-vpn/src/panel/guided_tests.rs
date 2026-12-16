//! The options of a plugin with rows of its own, filled in as rows and not as a list.

use sysdeck_core::vpn_plugins::Plugin;

use super::{
    tests::{press, sent, unopened},
    *,
};
use crate::{
    model::{Kind, Vpn, tests::vpn},
    nm::Report,
};

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn type_in(panel: &mut VpnPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

fn of(kind: Kind) -> VpnPanel {
    unopened(vec![Vpn {
        kind,
        ..vpn("work", VpnState::Inactive)
    }])
}

fn arrive(panel: &mut VpnPanel, options: &[(&str, &str)]) {
    panel.apply(Box::new(Message::Options(Ok(pairs(options)))));
}

#[test]
fn o_fills_in_the_vpn_of_a_known_plugin_as_rows() {
    for kind in [Kind::OpenVpn, Kind::Other("openconnect".into())] {
        let mut panel = of(kind);
        press(&mut panel, KeyCode::Char('o'));
        arrive(&mut panel, &[("gateway", "g")]);
        assert!(panel.options.guided.is_some() && panel.options.form.is_none());
        assert!(panel.captures_text());
    }
}

#[test]
fn a_capital_o_and_a_plugin_without_rows_get_the_plain_list() {
    let mut panel = of(Kind::OpenVpn);
    press(&mut panel, KeyCode::Char('O'));
    arrive(&mut panel, &[]);
    assert!(panel.options.form.is_some() && panel.options.guided.is_none());
    let mut panel = of(Kind::Other("nobody".into()));
    press(&mut panel, KeyCode::Char('o'));
    arrive(&mut panel, &[]);
    assert!(panel.options.form.is_some() && panel.options.guided.is_none());
}

#[test]
fn the_rows_are_saved_as_options_and_close() {
    let mut panel = of(Kind::Other("openconnect".into()));
    press(&mut panel, KeyCode::Char('o'));
    arrive(&mut panel, &[("gateway", "a"), ("lasttoken", "t")]);
    press(&mut panel, KeyCode::Tab);
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, "/ca.pem");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.options.guided.is_none() && !panel.captures_text());
    let save = Command::SaveOptions {
        profile: "/p/work".into(),
        options: pairs(&[
            ("gateway", "a"),
            ("lasttoken", "t"),
            ("protocol", "anyconnect"),
            ("cacert", "/ca.pem"),
        ]),
        reapply: false,
    };
    assert_eq!(sent(&mut panel).last(), Some(&save));
}

#[test]
fn escape_closes_the_rows_and_saves_nothing() {
    let mut panel = of(Kind::OpenVpn);
    press(&mut panel, KeyCode::Char('o'));
    arrive(&mut panel, &[]);
    press(&mut panel, KeyCode::Esc);
    assert!(panel.options.guided.is_none() && !panel.captures_text());
    assert_eq!(sent(&mut panel).len(), 1);
}

#[test]
fn a_new_vpn_opens_its_rows_once_it_is_saved() {
    let mut panel = unopened(vec![]);
    press(&mut panel, KeyCode::Char('a'));
    let openconnect = Plugin {
        name: "openconnect".into(),
        service: "org.freedesktop.NetworkManager.openconnect".into(),
    };
    panel.apply(Box::new(Message::Plugins(vec![openconnect])));
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, "office");
    press(&mut panel, KeyCode::Enter);
    let report = Report {
        profile: "/new".into(),
        name: "office".into(),
        ignored: vec![],
    };
    panel.apply(Box::new(Message::Created(Ok(report))));
    arrive(&mut panel, &[]);
    assert!(panel.options.guided.is_some(), "rows, not a list");
}

#[test]
fn a_vpn_that_was_not_saved_leaves_no_plugin_behind() {
    let mut panel = unopened(vec![]);
    panel.adding.creating = Some("openconnect".into());
    panel.pending = 1;
    panel.apply(Box::new(Message::Created(Err("no".into()))));
    assert_eq!(panel.adding.creating, None);
}

#[test]
fn the_panel_draws_the_rows_over_itself() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut panel = of(Kind::Other("openconnect".into()));
    press(&mut panel, KeyCode::Char('o'));
    arrive(&mut panel, &[]);
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let screen: String = (0..30)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect();
    assert!(screen.contains("Gateway"));
}

#[test]
fn rows_nobody_could_ask_for_are_not_waited_on() {
    let mut panel = of(Kind::OpenVpn);
    for _ in 0..=super::QUEUED_COMMANDS {
        press(&mut panel, KeyCode::Enter);
    }
    press(&mut panel, KeyCode::Char('o'));
    arrive(&mut panel, &[]);
    assert!(panel.options.guided.is_none());
}
