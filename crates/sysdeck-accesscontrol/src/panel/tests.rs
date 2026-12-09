use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::security::mac::Mac;

use super::*;
use crate::{
    event::Kind,
    job::tests::{Fake, event},
};

fn panel() -> AccessControlPanel {
    AccessControlPanel::with(Arc::new(Fake::new(Mac::AppArmor, Ok(vec![]))))
}

fn seen(
    mac: Mac,
    events: Result<Vec<Event>, Trouble>,
    facts: Vec<(&'static str, String)>,
) -> Box<Reading> {
    Box::new(Reading {
        status: Status {
            mac,
            modules: "capability,apparmor".into(),
            facts,
        },
        events,
    })
}

fn two() -> AccessControlPanel {
    let mut panel = panel();
    panel.apply(seen(
        Mac::AppArmor,
        Ok(vec![
            event("brave", Kind::Denied, 2_000_000),
            event("curl", Kind::Logged, 1_000_000),
        ]),
        vec![("apparmor_enabled", "Y".into())],
    ));
    panel
}

fn press(panel: &mut AccessControlPanel, c: char) {
    panel.handle_key(KeyCode::Char(c), Focus::Work);
}

fn screen(panel: &mut AccessControlPanel) -> String {
    let mut terminal = Terminal::new(TestBackend::new(120, 24)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..24)
        .map(|y| {
            (0..120)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn nothing_is_read_until_the_panel_is_opened_and_then_only_once() {
    let mut panel = panel();
    assert!(panel.seen.is_none() && panel.waiting.is_some());
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
}

#[tokio::test]
async fn opening_reads_the_machine_through_the_job() {
    let mut panel = AccessControlPanel::with(Arc::new(Fake::new(
        Mac::AppArmor,
        Ok(vec![event("brave", Kind::Denied, 5)]),
    )));
    let job = panel.on_open().pop().expect("a job");
    let (tx, mut updates) = mpsc::channel(4);
    tokio::spawn(job.into_future(tx));
    let update = updates.recv().await.expect("the job answers");
    assert_eq!(update.panel, crate::ID);
    panel.apply(update.message);
    assert_eq!(panel.events().len(), 1);
}

#[test]
fn r_reads_again_and_other_keys_ask_nothing() {
    let mut panel = panel();
    let (asks, mut waiting) = mpsc::channel(QUEUED);
    panel.asks = asks;
    press(&mut panel, 'x');
    assert!(waiting.try_recv().is_err());
    press(&mut panel, 'r');
    assert!(waiting.try_recv().is_ok());
    assert!(panel.seen.is_none());
}

#[test]
fn the_cursor_stays_inside_the_list_and_keys_wait_for_the_focus() {
    let mut panel = two();
    for _ in 0..5 {
        press(&mut panel, 'j');
    }
    assert_eq!(panel.selected().unwrap().comm, "curl");
    panel.handle_key(KeyCode::Char('k'), Focus::Sidebar);
    assert_eq!(panel.cursor, 1);
    press(&mut panel, 'k');
    assert_eq!(panel.selected().unwrap().comm, "brave");
}

#[test]
fn it_says_what_runs_and_lists_the_refusals_with_the_logged_ones_apart() {
    let mut panel = two();
    let screen = screen(&mut panel);
    for wanted in [
        "AppArmor",
        "capability,apparmor",
        "Enabled in the kernel: Y",
        "need root",
        "DENIED",
        "LOGGED",
        "brave",
        "open /etc/shadow (app-brave)",
        "The line as written",
    ] {
        assert!(screen.contains(wanted), "{wanted}\n{screen}");
    }
}

#[test]
fn what_cannot_be_shown_is_said() {
    for (mac, events, wanted) in [
        (Mac::None, Ok(vec![]), "nothing confines a program"),
        (Mac::None, Ok(vec![]), "nothing to watch"),
        (
            Mac::AppArmor,
            Err(Trouble::Unreadable),
            "cannot be read by your user",
        ),
        (
            Mac::AppArmor,
            Err(Trouble::Other("boom".into())),
            "Cannot read the journal: boom",
        ),
        (Mac::AppArmor, Ok(vec![]), "Nothing refused in the journal"),
    ] {
        let mut panel = panel();
        assert!(screen(&mut panel).contains("Reading the machine"));
        panel.apply(seen(mac, events, vec![]));
        let screen = screen(&mut panel);
        assert!(screen.contains(wanted), "{wanted}\n{screen}");
    }
}
