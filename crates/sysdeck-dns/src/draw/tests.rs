use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{
    model::Source,
    testing::{loaded, press, snapshot},
};
use crossterm::event::KeyCode;
use sysdeck_panel::PanelView;

fn screen(panel: &mut DnsPanel, width: u16, height: u16) -> String {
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
fn the_state_the_servers_by_interface_and_the_numbers_are_drawn() {
    let mut panel = loaded();
    let text = screen(&mut panel, 120, 50);
    for wanted in [
        "systemd-resolved",
        "allow-downgrade",
        "192.168.1.1 (wlan0)",
        "global",
        "9.9.9.9",
        "wlan0",
        "192.168.1.1  fe80::1",
        "fallback",
        "~.",
        "lan",
        "120 entries · 900 hits · 100 misses · 90 %",
        "2 now · 4321 in all",
        "10 signed",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn before_a_lookup_it_says_how_and_after_it_the_answer_is_drawn() {
    let mut panel = loaded();
    assert!(screen(&mut panel, 150, 50).contains("looks up a name"));
    panel.looked = Some(Ok(Answer {
        query: Query::Name("kernel.org".into()),
        results: vec!["93.0.0.1".into()],
        canonical: Some("canonical.example".into()),
        from: Source::of((1 << 20) | (1 << 9)),
    }));
    let text = screen(&mut panel, 150, 50);
    for wanted in [
        "kernel.org",
        "canonical.example",
        "93.0.0.1",
        "from the cache",
        "signed and checked",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn a_failed_lookup_and_an_empty_answer_are_told() {
    let mut panel = loaded();
    panel.looked = Some(Err("'x.invalid' not found".into()));
    assert!(screen(&mut panel, 150, 50).contains("'x.invalid' not found"));
    panel.looked = Some(Ok(Answer {
        query: Query::Address("1.1.1.1".parse().unwrap()),
        results: vec![],
        canonical: None,
        from: Source::default(),
    }));
    assert!(screen(&mut panel, 150, 50).contains("no answer"));
}

#[test]
fn a_machine_with_nothing_set_says_so_and_the_cache_rate_does_not_divide_by_zero() {
    let mut panel = loaded();
    let mut empty = snapshot();
    empty.servers.clear();
    empty.domains.clear();
    empty.current = None;
    empty.cache = Cache::default();
    panel.status = Load::Ready(empty);
    let text = screen(&mut panel, 120, 50);
    assert!(text.contains("no server is set"), "{text}");
    assert!(text.contains("none"), "{text}");
    assert!(text.contains("0 entries · 0 hits · 0 misses · -"), "{text}");
}

#[test]
fn the_state_before_and_after_and_the_notice_are_told() {
    let mut panel = DnsPanel::new();
    assert!(screen(&mut panel, 80, 6).contains("Reading systemd-resolved"));
    panel.status = Load::Failed("not running".into());
    assert!(screen(&mut panel, 80, 6).contains("not running"));
    let mut panel = loaded();
    panel.pending = 1;
    assert!(screen(&mut panel, 120, 50).contains("Working..."));
    panel.pending = 0;
    panel.notice = Some("nope".into());
    assert!(screen(&mut panel, 120, 50).contains("nope"));
}

#[test]
fn the_box_is_drawn_over_the_panel_and_a_small_terminal_does_not_panic() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Char('/'));
    assert!(screen(&mut panel, 100, 30).contains("A name (kernel.org)"));
    for (w, h) in [(10, 3), (30, 1), (1, 1), (0, 0)] {
        let _ = screen(&mut panel, w, h);
    }
}
