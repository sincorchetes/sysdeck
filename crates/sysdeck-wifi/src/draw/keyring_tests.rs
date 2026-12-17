//! What the header says about where new passwords go.

use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{
    model::Snapshot,
    panel::tests::{ready, snapshot},
};

fn header_of(keyring_open: bool, keep: bool) -> String {
    let mut panel = ready(Snapshot {
        keyring_open,
        ..snapshot(true, LinkState::Connected, vec![])
    });
    panel.keep = keep;
    let mut terminal = Terminal::new(TestBackend::new(110, 8)).unwrap();
    terminal.draw(|f| draw(&mut panel, f, f.area())).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..8)
        .map(|y| {
            (0..110)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn it_says_the_keyring_when_that_is_where_they_go() {
    assert!(header_of(true, true).contains("Passwords: keyring"));
}

#[test]
fn it_says_the_connection_when_the_user_turned_the_keyring_off() {
    let shown = header_of(true, false);
    assert!(shown.contains("Passwords: connection"), "{shown}");
    assert!(!shown.contains("keyring not open"));
}

#[test]
fn it_says_so_when_the_keyring_is_not_open_and_so_the_connection_is_where_they_go() {
    for keep in [true, false] {
        let shown = header_of(false, keep);
        assert!(
            shown.contains("Passwords: connection (keyring not open)"),
            "{shown}"
        );
    }
}
