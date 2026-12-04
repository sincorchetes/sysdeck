use ratatui::{Terminal, backend::TestBackend};
use sysdeck_packagekit::{Event, Info, Progress, Status};

use super::*;
use crate::{
    job::{Message, Work},
    testing::{explained, package, press, ready, sent, three, update},
};
use crossterm::event::KeyCode;
use sysdeck_panel::PanelView;

fn screen(panel: &mut UpdatesPanel, width: u16, height: u16) -> String {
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

fn has(text: &str, wanted: &[&str]) {
    for wanted in wanted {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn the_updates_are_drawn_with_their_urgency_name_version_and_summary() {
    let mut panel = ready("fedora;40;x86_64", three());
    let text = screen(&mut panel, 120, 12);
    has(
        &text,
        &[
            "3 updates",
            "via dummy",
            "[ ] ",
            "security",
            "kernel",
            "bugfix",
            "gtkhtml2",
            "normal",
            "powertop",
            "1.0",
            "The kernel package",
            "1 of 3",
        ],
    );
    assert!(
        text.find("kernel").unwrap() < text.find("powertop").unwrap(),
        "the most urgent first"
    );
}

#[test]
fn what_is_marked_is_shown_and_counted() {
    let mut panel = ready("fedora;40;x86_64", three());
    press(&mut panel, KeyCode::Char(' '));
    let text = screen(&mut panel, 120, 12);
    has(&text, &["[x] ", "1 marked"]);
    press(&mut panel, KeyCode::Char('s'));
    has(&screen(&mut panel, 120, 12), &["security only"]);
}

#[test]
fn nothing_to_update_and_nothing_security_are_said() {
    let mut panel = ready("fedora;40;x86_64", vec![]);
    has(&screen(&mut panel, 100, 8), &["Everything is up to date."]);
    let mut panel = ready("fedora;40;x86_64", vec![update(Info::Normal, "a")]);
    press(&mut panel, KeyCode::Char('s'));
    has(&screen(&mut panel, 100, 8), &["no security updates"]);
}

#[test]
fn each_state_before_the_list_says_what_is_going_on() {
    let mut panel = UpdatesPanel::new();
    has(&screen(&mut panel, 100, 8), &["Looking for updates"]);
    panel.apply(Box::new(Message::Daemon(Err(
        sysdeck_packagekit::Error::Unavailable,
    ))));
    has(
        &screen(&mut panel, 100, 8),
        &["PackageKit is not available", "to look again"],
    );
    let mut failed = UpdatesPanel::new();
    failed.apply(Box::new(Message::Updates(Err(
        sysdeck_packagekit::Error::Failed("boom".into()),
    ))));
    has(&screen(&mut failed, 100, 8), &["boom"]);
}

#[test]
fn a_declarative_system_says_where_its_updates_are_decided() {
    let mut panel = ready("nixos;26.05;x86_64", three());
    has(
        &screen(&mut panel, 120, 12),
        &["declarative (NixOS)", "nixos-rebuild", "kernel"],
    );
}

#[test]
fn the_question_shows_what_would_change_what_would_go_and_the_restart() {
    let mut panel = ready("fedora;40;x86_64", three());
    press(&mut panel, KeyCode::Char('u'));
    let ids = match sent(&mut panel).as_slice() {
        [crate::job::Request::Plan(ids)] => ids.clone(),
        other => panic!("{other:?}"),
    };
    panel.apply(Box::new(Message::Plan {
        ids,
        result: Ok(vec![
            package(Info::Updating, "kernel"),
            package(Info::Installing, "libnew"),
            package(Info::Removing, "oldlib"),
        ]),
    }));
    let text = screen(&mut panel, 120, 24);
    has(
        &text,
        &[
            "Update 1 packages?",
            "1 to update",
            "1 new",
            "1 to remove",
            "Removes: oldlib",
            "machine must be restarted",
            "y: update",
        ],
    );
}

#[test]
fn what_is_being_done_takes_the_panel_and_the_notice_stays_in_the_foot_after_closing_it() {
    let mut panel = ready("fedora;40;x86_64", three());
    press(&mut panel, KeyCode::Char('r'));
    has(&screen(&mut panel, 120, 8), &["Starting", "c: stop"]);
    panel.apply(Box::new(Message::Event(Event::Progress(Progress {
        status: Status::Downloading,
        percent: Some(42),
    }))));
    has(
        &screen(&mut panel, 120, 8),
        &["Downloading", "42%", "c: stop"],
    );
    panel.apply(Box::new(Message::Done {
        work: Work::Refresh,
        result: Ok(sysdeck_packagekit::Finished {
            exit: sysdeck_packagekit::Exit::Success,
            error: None,
        }),
    }));
    has(
        &screen(&mut panel, 120, 8),
        &["package lists were refreshed", "Esc: close"],
    );
    press(&mut panel, KeyCode::Esc);
    has(
        &screen(&mut panel, 120, 8),
        &["package lists were refreshed", "3 updates"],
    );
}

#[test]
fn an_update_is_opened_with_its_text_its_cves_bugs_and_changes() {
    let updates = vec![explained(
        Info::Security,
        "kernel",
        Restart::System,
        &["CVE-2026-1"],
    )];
    let mut panel = ready("fedora;40;x86_64", updates);
    press(&mut panel, KeyCode::Enter);
    has(
        &screen(&mut panel, 120, 20),
        &[
            "kernel 1.0",
            "Esc closes",
            "security",
            "the machine must be restarted",
            "2026-01-02T03:04:05",
            "CVE-2026-1",
            "http://bugs/1",
            "Fixes things in kernel.",
            "Second line.",
            "1.0: first",
        ],
    );
    let mut plain = ready("fedora;40;x86_64", vec![update(Info::Normal, "bare")]);
    press(&mut plain, KeyCode::Enter);
    has(&screen(&mut plain, 120, 12), &["Asking PackageKit"]);
    plain.apply(Box::new(Message::Detail {
        id: crate::testing::id("bare"),
        result: Ok(None),
    }));
    let said = screen(&mut plain, 120, 12);
    has(&said, &["nothing more to say"]);
    assert!(!said.contains("nothing to restart"), "{said}");
}

#[test]
fn a_small_terminal_does_not_panic_in_any_state() {
    let mut panel = ready("nixos;26.05;x86_64", three());
    press(&mut panel, KeyCode::Char('u'));
    for (w, h) in [(10, 3), (30, 1), (1, 1), (0, 0), (200, 2)] {
        let _ = screen(&mut panel, w, h);
    }
    press(&mut panel, KeyCode::Enter);
    for (w, h) in [(10, 3), (1, 1), (0, 0)] {
        let _ = screen(&mut panel, w, h);
    }
}
