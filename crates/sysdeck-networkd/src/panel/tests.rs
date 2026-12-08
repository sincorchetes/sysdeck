use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::model::{self, tests::JSON};

fn read(links: Result<Vec<Link>, Failure>) -> NetworkdPanel {
    let mut panel = NetworkdPanel::default();
    panel.apply(Box::new(Reading { links, done: None }));
    panel
}

fn loaded() -> NetworkdPanel {
    read(Ok(model::links(JSON).unwrap()))
}

fn press(panel: &mut NetworkdPanel, key: char) -> usize {
    panel.handle_key(KeyCode::Char(key), Focus::Work).len()
}

fn screen(panel: &mut NetworkdPanel) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let cells = terminal.backend().buffer().content();
    cells.iter().map(|c| c.symbol()).collect()
}

#[test]
fn the_interface_and_where_its_settings_come_from_are_shown() {
    let shown = screen(&mut loaded());
    for part in ["ens3", "10.0.0.5/24", "10.0.0.1", "1.1.1.1", "netplan"] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
}

#[test]
fn an_action_is_asked_only_after_a_yes() {
    let mut panel = loaded();
    for (key, action) in [
        ('c', Action::Reconfigure(2)),
        ('n', Action::Renew(2)),
        ('R', Action::Reload),
    ] {
        assert_eq!(press(&mut panel, key), 0);
        assert_eq!(panel.asking, Some(action));
        assert_eq!(press(&mut panel, 'x'), 0);
    }
    press(&mut panel, 'c');
    assert_eq!(press(&mut panel, 'y'), 1);
    assert_eq!(press(&mut panel, 'c'), 0);
    assert!(panel.asking.is_none(), "one thing at a time");
}

#[test]
fn a_machine_without_networkd_says_so_and_offers_nothing() {
    let mut panel = read(Err(Failure::NotRunning));
    assert!(screen(&mut panel).contains("not running"));
    press(&mut panel, 'R');
    assert!(panel.asking.is_none());
}
