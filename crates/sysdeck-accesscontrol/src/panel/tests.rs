use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::security::mac::Mac;

use super::*;
use crate::{
    event::Kind,
    job::{
        Reading,
        tests::{Fake, FakeSwitch, event},
    },
};

pub(super) fn panel_on(mac: Mac, switch: Arc<FakeSwitch>) -> AccessControlPanel {
    AccessControlPanel::with(Arc::new(Fake::new(mac, Ok(vec![]))), switch)
}

fn panel() -> AccessControlPanel {
    panel_on(Mac::AppArmor, Arc::default())
}

fn seen(
    mac: Mac,
    events: Result<Vec<Event>, Trouble>,
    facts: Vec<(&'static str, String)>,
) -> Box<Message> {
    Box::new(Message::Read(Reading {
        status: Status {
            mac,
            modules: "capability,apparmor".into(),
            facts,
        },
        events,
        booleans: vec![],
    }))
}

pub(super) fn two() -> AccessControlPanel {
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

pub(super) fn press(panel: &mut AccessControlPanel, c: char) {
    panel.handle_key(KeyCode::Char(c), Focus::Work);
}

pub(super) fn screen(panel: &mut AccessControlPanel) -> String {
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
    let mut panel = AccessControlPanel::with(
        Arc::new(Fake::new(
            Mac::AppArmor,
            Ok(vec![event("brave", Kind::Denied, 5)]),
        )),
        Arc::new(FakeSwitch::default()),
    );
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
    assert_eq!(waiting.try_recv(), Ok(Request::Read));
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

pub(super) fn selinux(enforcing: bool) -> AccessControlPanel {
    let mut panel = panel_on(Mac::SeLinux { enforcing }, Arc::default());
    panel.apply(seen(Mac::SeLinux { enforcing }, Ok(vec![]), vec![]));
    panel
}

/// Takes the place of the job: what the panel asks from now on arrives here.
pub(super) fn spy(panel: &mut AccessControlPanel) -> mpsc::Receiver<Request> {
    let (asks, waiting) = mpsc::channel(QUEUED);
    panel.asks = asks;
    waiting
}

#[test]
fn m_asks_first_and_yes_sends_the_other_mode_with_the_one_that_was_seen() {
    let mut panel = selinux(true);
    let mut waiting = spy(&mut panel);
    press(&mut panel, 'm');
    assert!(panel.captures_text(), "the keys are the answer now");
    assert!(waiting.try_recv().is_err(), "nothing before the yes");
    assert!(screen(&mut panel).contains("permissive until the next boot"));
    press(&mut panel, 'y');
    assert_eq!(
        waiting.try_recv(),
        Ok(Request::SetMode {
            enforcing: false,
            seen: true
        })
    );
    assert!(!panel.captures_text());
}

#[test]
fn from_permissive_the_question_is_about_enforcing() {
    let mut panel = selinux(false);
    press(&mut panel, 'm');
    assert!(screen(&mut panel).contains("enforce again"));
    assert_eq!(
        panel.pending,
        Some(Pending::Mode {
            enforcing: true,
            seen: false
        })
    );
}

#[test]
fn any_other_key_is_a_no() {
    for key in ['n', 'x', 'm'] {
        let mut panel = selinux(true);
        let mut waiting = spy(&mut panel);
        press(&mut panel, 'm');
        press(&mut panel, key);
        assert!(
            panel.pending.is_none() && waiting.try_recv().is_err(),
            "{key}"
        );
    }
}

#[test]
fn without_selinux_m_asks_nothing() {
    let mut panel = two();
    press(&mut panel, 'm');
    assert!(panel.pending.is_none());
    let mut panel = panel_on(Mac::AppArmor, Arc::default());
    press(&mut panel, 'm');
    assert!(panel.pending.is_none(), "nothing was read yet");
}

#[test]
fn what_the_service_said_is_shown_and_the_reading_that_follows_keeps_it() {
    let mut panel = selinux(true);
    panel.apply(Box::new(Message::Done(Err("polkit said no".into()))));
    panel.apply(seen(Mac::SeLinux { enforcing: true }, Ok(vec![]), vec![]));
    assert!(screen(&mut panel).contains("Nothing was changed: polkit said no"));
    panel.apply(Box::new(Message::Done(Ok(()))));
    assert!(screen(&mut panel).contains("The change was made (until the next boot)"));
    press(&mut panel, 'm');
    assert!(panel.notice.is_none(), "asking again clears it");
}

#[tokio::test]
async fn yes_reaches_the_service_through_the_job() {
    let switch = Arc::new(FakeSwitch::default());
    let mut panel = panel_on(Mac::SeLinux { enforcing: true }, Arc::clone(&switch));
    let job = panel.on_open().pop().expect("a job");
    let (tx, mut updates) = mpsc::channel(8);
    tokio::spawn(job.into_future(tx));
    let update = updates.recv().await.expect("the first reading");
    panel.apply(update.message);
    press(&mut panel, 'm');
    press(&mut panel, 'y');
    for _ in 0..2 {
        let update = updates.recv().await.expect("the answer and the reading");
        panel.apply(update.message);
    }
    assert_eq!(*switch.asked.lock().unwrap(), [(false, true)]);
    assert!(panel.notice.as_ref().is_some_and(|(_, good)| *good));
}
