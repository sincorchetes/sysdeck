//! What the line below the list says about where the password of an imported VPN goes.

use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{model::Snapshot, panel::tests::snapshot};

fn footer_of(keyring_open: bool, keep: bool) -> String {
    let mut panel = VpnPanel::new();
    panel.status = Load::Ready(Snapshot {
        keyring_open,
        ..snapshot(vec![])
    });
    panel.keep = keep;
    let mut terminal = Terminal::new(TestBackend::new(100, 6)).unwrap();
    terminal.draw(|f| draw(&mut panel, f, f.area())).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..6)
        .map(|y| {
            (0..100)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn it_says_the_keyring_when_that_is_where_they_go() {
    assert!(footer_of(true, true).contains("Passwords of new VPNs: keyring"));
}

#[test]
fn it_says_each_time_when_the_user_turned_the_keyring_off() {
    let shown = footer_of(true, false);
    assert!(shown.contains("asked each time"), "{shown}");
    assert!(!shown.contains("keyring not open"));
}

#[test]
fn it_says_so_when_the_keyring_is_not_open() {
    for keep in [true, false] {
        let shown = footer_of(false, keep);
        assert!(
            shown.contains("asked each time (keyring not open)"),
            "{shown}"
        );
    }
}

#[test]
fn what_just_happened_comes_before_it() {
    let mut panel = VpnPanel::new();
    panel.status = Load::Ready(Snapshot {
        keyring_open: true,
        ..snapshot(vec![])
    });
    panel.info = Some("a VPN was made".into());
    let mut terminal = Terminal::new(TestBackend::new(100, 6)).unwrap();
    terminal.draw(|f| draw(&mut panel, f, f.area())).unwrap();
    let text: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect();
    assert!(text.contains("a VPN was made") && !text.contains("Passwords of new"));
}
