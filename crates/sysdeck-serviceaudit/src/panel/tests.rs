use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::security::{Finding, Report, mac::Mac};

use super::*;
use crate::job::tests::Fake;

fn panel() -> ServiceAuditPanel {
    ServiceAuditPanel::with(Arc::new(Fake { refuse: false }))
}

fn press(panel: &mut ServiceAuditPanel, c: char) {
    panel.handle_key(KeyCode::Char(c), Focus::Work);
}

/// Takes the place of the job: what the panel asks from now on arrives here.
fn spy(panel: &mut ServiceAuditPanel) -> mpsc::Receiver<bool> {
    let (asks, waiting) = mpsc::channel(QUEUED);
    panel.asks = asks;
    waiting
}

fn asks(waiting: &mut mpsc::Receiver<bool>) -> Vec<bool> {
    std::iter::from_fn(|| waiting.try_recv().ok()).collect()
}

fn reading(user: bool, reports: Vec<Report>) -> Box<Reading> {
    Box::new(Reading {
        user,
        result: Ok(Audit {
            mac: Mac::AppArmor,
            reports,
        }),
    })
}

fn report(unit: &str, exposure: u32, open: Vec<Finding>) -> Report {
    Report {
        unit: unit.into(),
        exposure,
        open,
        known: 5,
    }
}

fn screen(panel: &mut ServiceAuditPanel) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..24)
        .map(|y| {
            (0..100)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn nothing_is_read_until_the_panel_is_opened_and_then_only_once() {
    let mut panel = panel();
    assert!(panel.result.is_none() && panel.waiting.is_some());
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
}

#[tokio::test]
async fn opening_reads_the_system_services_through_the_job() {
    let mut panel = panel();
    let job = panel.on_open().pop().expect("a job");
    let (tx, mut updates) = mpsc::channel(4);
    tokio::spawn(job.into_future(tx));
    let update = updates.recv().await.expect("the job answers");
    assert_eq!(update.panel, crate::ID);
    panel.apply(update.message);
    assert!(matches!(panel.result, Some(Ok(_))));
}

#[test]
fn u_reads_the_other_manager_and_r_reads_again() {
    let mut panel = panel();
    let mut waiting = spy(&mut panel);
    press(&mut panel, 'u');
    press(&mut panel, 'r');
    assert_eq!(asks(&mut waiting), [true, true]);
    // The late answer about the system is not shown as the user's.
    panel.apply(reading(false, vec![]));
    assert!(panel.result.is_none());
}

#[test]
fn the_cursor_stays_inside_the_list() {
    let mut panel = panel();
    panel.apply(reading(
        false,
        vec![
            report("a.service", 50, vec![]),
            report("b.service", 50, vec![]),
        ],
    ));
    for _ in 0..5 {
        press(&mut panel, 'j');
    }
    assert_eq!(panel.selected().unwrap().unit, "b.service");
    press(&mut panel, 'k');
    assert_eq!(panel.selected().unwrap().unit, "a.service");
}

#[test]
fn keys_are_ignored_while_the_sidebar_has_the_focus() {
    let mut panel = panel();
    panel.handle_key(KeyCode::Char('u'), Focus::Sidebar);
    assert!(!panel.user);
}

#[test]
fn it_lists_services_by_exposure_and_says_what_the_one_under_the_cursor_leaves_open() {
    let mut panel = panel();
    assert!(screen(&mut panel).contains("Asking systemd"));
    let leaky = vec![Finding {
        name: "PrivateTmp",
        weight: 10,
    }];
    panel.apply(reading(
        false,
        vec![
            report("leaky.service", 95, leaky),
            report("tight.service", 0, vec![]),
        ],
    ));
    let screen = screen(&mut panel);
    for wanted in [
        "9.5",
        "UNSAFE",
        "leaky.service",
        "SAFE",
        "tight.service",
        "PrivateTmp",
        "AppArmor",
        "[10]",
    ] {
        assert!(screen.contains(wanted), "{wanted}\n{screen}");
    }
}

#[test]
fn a_failed_reading_is_said_and_control_characters_are_not_drawn() {
    let mut panel = panel();
    panel.apply(Box::new(Reading {
        user: false,
        result: Err("bad\u{1b}[2J".into()),
    }));
    let screen = screen(&mut panel);
    assert!(screen.contains("Cannot audit: bad?[2J"), "{screen}");
}

#[test]
fn a_documented_exception_says_so_and_keeps_its_score() {
    let mut panel = panel();
    let open = vec![Finding {
        name: "NoNewPrivileges",
        weight: 10,
    }];
    panel.apply(reading(
        false,
        vec![
            report("sysdeck-entryd.service", 97, open.clone()),
            report("other.service", 50, open),
        ],
    ));
    let screen = screen(&mut panel);
    assert!(screen.contains("9.7"), "{screen}");
    assert!(screen.contains("UNSAFE"), "{screen}");
    assert!(screen.contains("Documented exception"), "{screen}");
    assert!(screen.contains("NoNewPrivileges"), "{screen}");
    panel.handle_key(KeyCode::Char('j'), Focus::Work);
    let screen = self::screen(&mut panel);
    assert!(!screen.contains("Documented exception"), "{screen}");
    assert!(screen.contains("5.0"), "{screen}");
}
