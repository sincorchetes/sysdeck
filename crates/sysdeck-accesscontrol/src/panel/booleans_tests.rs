use sysdeck_core::security::mac::{Boolean, Mac};

use super::{
    tests::{panel_on, press, screen, selinux, spy, two},
    *,
};
use crate::job::{Reading, tests::FakeSwitch};

fn boolean(name: &str, on: bool, pending: bool) -> Boolean {
    Boolean {
        name: name.into(),
        on,
        pending,
    }
}

/// SELinux, enforcing, with a few booleans, and the view of the booleans on.
fn with_booleans() -> AccessControlPanel {
    let mut panel = selinux(true);
    panel.apply(Box::new(Message::Read(Reading {
        status: Status {
            mac: Mac::SeLinux { enforcing: true },
            ..Status::default()
        },
        events: Ok(vec![]),
        booleans: vec![
            boolean("allow_ftpd_anon_write", false, false),
            boolean("httpd_can_network_connect", true, true),
            boolean("httpd_enable_cgi", false, true),
        ],
    })));
    press(&mut panel, 'b');
    panel
}

#[test]
fn b_shows_the_booleans_only_where_selinux_runs() {
    let mut panel = two();
    press(&mut panel, 'b');
    assert_eq!(panel.view, View::Refusals, "AppArmor has none");
    let mut panel = with_booleans();
    assert_eq!(panel.view, View::Booleans);
    let screen = screen(&mut panel);
    for wanted in [
        "Booleans of the policy (3)",
        "httpd_can_network_connect",
        "on",
        "off",
        "waiting to be committed",
    ] {
        assert!(screen.contains(wanted), "{wanted}\n{screen}");
    }
    press(&mut panel, 'b');
    assert_eq!(panel.view, View::Refusals);
}

#[test]
fn t_asks_to_turn_the_boolean_under_the_cursor_and_yes_sends_what_was_seen() {
    let mut panel = with_booleans();
    let mut waiting = spy(&mut panel);
    press(&mut panel, 'j');
    press(&mut panel, 't');
    assert!(screen(&mut panel).contains("Turn the boolean httpd_can_network_connect off"));
    assert!(waiting.try_recv().is_err(), "nothing before the yes");
    press(&mut panel, 'y');
    assert_eq!(
        waiting.try_recv(),
        Ok(Request::SetBoolean {
            name: "httpd_can_network_connect".into(),
            value: false,
            seen: true
        })
    );
}

#[test]
fn a_boolean_with_a_change_waiting_is_left_alone() {
    let mut panel = with_booleans();
    press(&mut panel, 'G');
    for _ in 0..2 {
        press(&mut panel, 'j');
    }
    press(&mut panel, 't');
    assert!(
        panel.pending.is_none(),
        "the one under the cursor waits for a commit"
    );
}

#[test]
fn the_filter_keeps_the_booleans_that_have_the_text() {
    let mut panel = with_booleans();
    press(&mut panel, '/');
    assert!(panel.captures_text());
    for c in "HTTPD".chars() {
        press(&mut panel, c);
    }
    panel.handle_key(KeyCode::Enter, Focus::Work);
    assert_eq!(panel.booleans_shown().len(), 2);
    let screen = screen(&mut panel);
    assert!(screen.contains("that have \"HTTPD\" (2)"), "{screen}");
    assert!(!screen.contains("allow_ftpd_anon_write"));
}

#[test]
fn a_filter_that_matches_nothing_says_so_and_asks_nothing() {
    let mut panel = with_booleans();
    panel.booleans.filter = "zzz".into();
    assert!(screen(&mut panel).contains("No boolean has \"zzz\""));
    press(&mut panel, 't');
    assert!(panel.pending.is_none());
}

#[tokio::test]
async fn a_boolean_reaches_the_service_through_the_job() {
    let switch = Arc::new(FakeSwitch::default());
    let mut panel = panel_on(Mac::SeLinux { enforcing: true }, Arc::clone(&switch));
    let job = panel.on_open().pop().expect("a job");
    let (tx, mut updates) = mpsc::channel(8);
    tokio::spawn(job.into_future(tx));
    let update = updates.recv().await.expect("the first reading");
    panel.apply(update.message);
    panel.apply(Box::new(Message::Read(Reading {
        status: Status {
            mac: Mac::SeLinux { enforcing: true },
            ..Status::default()
        },
        events: Ok(vec![]),
        booleans: vec![boolean("a_boolean", false, false)],
    })));
    press(&mut panel, 'b');
    press(&mut panel, 't');
    press(&mut panel, 'y');
    for _ in 0..2 {
        let update = updates.recv().await.expect("the answer and the reading");
        panel.apply(update.message);
    }
    assert_eq!(
        *switch.booleans_asked.lock().unwrap(),
        [("a_boolean".to_owned(), true, false)]
    );
    assert!(panel.notice.as_ref().is_some_and(|(_, good)| *good));
}
