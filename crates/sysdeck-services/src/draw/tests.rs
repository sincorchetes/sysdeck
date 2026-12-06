use std::sync::Arc;

use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::units::TimerEntry;
use sysdeck_panel::PanelView;

use std::time::Duration;

use super::{
    timers::{now_micros, span_text, when},
    *,
};
use crate::{job::Message, job::tests_support::Fake, model::Snapshot, panel::tests::panel};

fn text(panel: &mut ServicesPanel, width: u16, height: u16) -> String {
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
fn the_list_shows_each_service_with_its_state_and_the_detail_the_one_under_the_cursor() {
    let mut panel = panel();
    let screen = text(&mut panel, 100, 14);
    for wanted in [
        "broken.service",
        "sshd.service",
        "cups.service",
        "disabled",
        "The broken.service daemon",
        "At boot",
        "Any state",
    ] {
        assert!(screen.contains(wanted), "{wanted}\n{screen}");
    }
}

#[test]
fn nothing_is_drawn_wrong_before_the_first_reading_or_when_systemd_cannot_be_read() {
    let mut panel = ServicesPanel::with(Arc::new(Fake::default()));
    assert!(text(&mut panel, 80, 6).contains("Reading the services"));
    panel.apply(Box::new(Message::Snapshot(Err("no bus\u{1b}".into()))));
    let screen = text(&mut panel, 80, 6);
    assert!(screen.contains("Cannot read systemd: no bus?"), "{screen}");
}

#[test]
fn a_question_and_an_answer_take_the_footer() {
    let mut panel = panel();
    panel.handle_key(
        crossterm::event::KeyCode::Char('x'),
        sysdeck_panel::Focus::Work,
    );
    assert!(text(&mut panel, 100, 10).contains("stop broken.service? (y/n)"));
    panel.handle_key(
        crossterm::event::KeyCode::Char('n'),
        sysdeck_panel::Focus::Work,
    );
    panel.apply(Box::new(Message::Done(Err("denied".into()))));
    assert!(text(&mut panel, 100, 10).contains("Not done: denied"));
}

#[test]
fn the_timers_say_what_they_start_and_when() {
    let mut panel = panel();
    let now = now_micros();
    let hour = 3_600_000_000_u64;
    panel.apply(Box::new(Message::Snapshot(Ok(Snapshot {
        services: vec![],
        timers: vec![
            TimerEntry {
                name: "fstrim.timer".into(),
                activates: "fstrim.service".into(),
                next: Some(now + 2 * hour),
                last: Some(now - 26 * hour),
                user: true,
            },
            TimerEntry {
                name: "never.timer".into(),
                activates: "never.service".into(),
                next: None,
                last: None,
                user: true,
            },
        ],
        ..Snapshot::default()
    }))));
    panel.handle_key(
        crossterm::event::KeyCode::Char('t'),
        sysdeck_panel::Focus::Work,
    );
    let screen = text(&mut panel, 110, 8);
    for wanted in [
        "fstrim.timer",
        "fstrim.service",
        "in 2h",
        "ago",
        "never.timer",
    ] {
        assert!(screen.contains(wanted), "{wanted}\n{screen}");
    }
}

#[test]
fn moments_are_told_relative_to_now() {
    assert_eq!(when(None, 100, true), "-");
    assert!(when(Some(5_000_000), 1_000_000, true).starts_with("in "));
    assert!(when(Some(1_000_000), 5_000_000, false).ends_with(" ago"));
}

#[test]
fn a_span_is_rounded_to_the_unit_a_person_says() {
    for (seconds, expected) in [
        (40.0, "40s"),
        (900.0, "15min"),
        (7_199.9, "2h"),
        (93_600.0, "26h"),
        (400_000.0, "5d"),
    ] {
        assert_eq!(span_text(Duration::from_secs_f64(seconds)), expected);
    }
}

#[test]
fn the_header_says_the_default_target_and_the_one_the_machine_is_in() {
    use sysdeck_core::units::Targets;
    let mut panel = panel();
    panel.apply(Box::new(Message::Snapshot(Ok(Snapshot {
        system: Some(Targets {
            default: "graphical.target".into(),
            current: Some("multi-user.target".into()),
        }),
        user: Some(Targets {
            default: "default.target".into(),
            current: None,
        }),
        ..panel.snapshot.clone().unwrap()
    }))));
    let screen = text(&mut panel, 100, 12);
    assert!(screen.contains("Starts into: default.target"), "{screen}");
    assert!(screen.contains("Now in: unknown"), "{screen}");
    panel.handle_key(
        crossterm::event::KeyCode::Char('u'),
        sysdeck_panel::Focus::Work,
    );
    let screen = text(&mut panel, 100, 12);
    assert!(screen.contains("Starts into: graphical.target"), "{screen}");
    assert!(screen.contains("Now in: multi-user.target"), "{screen}");
}

#[test]
fn in_the_list_of_all_each_service_says_whose_it_is_and_the_footer_the_scope() {
    let mut panel = panel();
    assert!(text(&mut panel, 100, 12).contains("Your own services"));
    panel.handle_key(
        crossterm::event::KeyCode::Char('u'),
        sysdeck_panel::Focus::Work,
    );
    panel.handle_key(
        crossterm::event::KeyCode::Char('u'),
        sysdeck_panel::Focus::Work,
    );
    let screen = text(&mut panel, 100, 12);
    assert!(
        screen.contains("All the services") && screen.contains("user"),
        "{screen}"
    );
}

#[test]
fn the_form_of_a_new_service_is_drawn_over_the_list() {
    let mut panel = panel();
    panel.handle_key(
        crossterm::event::KeyCode::Char('n'),
        sysdeck_panel::Focus::Work,
    );
    let screen = text(&mut panel, 100, 24);
    for wanted in [
        "New USER service",
        "Command (full path)",
        "Wanted by (target)",
        "Enable and start now",
    ] {
        assert!(screen.contains(wanted), "{wanted}\n{screen}");
    }
}

#[test]
fn the_analysis_shows_the_stages_the_slowest_units_and_the_chain() {
    use crate::model::Analysis;
    use sysdeck_core::boot::{Link, Phase, Summary};

    let mut panel = panel();
    let press = |panel: &mut _, c| {
        sysdeck_panel::PanelView::handle_key(
            panel,
            crossterm::event::KeyCode::Char(c),
            sysdeck_panel::Focus::Work,
        );
    };
    press(&mut panel, 'a');
    assert!(text(&mut panel, 100, 16).contains("Asking systemd"));
    sysdeck_panel::PanelView::apply(
        &mut panel,
        Box::new(crate::job::Message::Analysis(
            false,
            Ok(Analysis {
                summary: Some(Summary {
                    phases: vec![(Phase::Kernel, 1_500_000)],
                    total: 9_000_000,
                }),
                blame: vec![("slow.service".into(), 4_200_000)],
                chain: vec![Link {
                    name: "graphical.target".into(),
                    at: 7_000_000,
                    took: 0,
                }],
            }),
        )),
    );
    let screen = text(&mut panel, 100, 16);
    for wanted in ["kernel 1.500s", "total 9.000s", "4.200s", "slow.service"] {
        assert!(screen.contains(wanted), "{wanted}\n{screen}");
    }
    press(&mut panel, 'c');
    let screen = text(&mut panel, 100, 16);
    assert!(
        screen.contains("graphical.target") && screen.contains("@7.000s"),
        "{screen}"
    );
}

#[test]
fn the_audit_lists_services_by_exposure_and_says_what_the_one_under_the_cursor_leaves_open() {
    use sysdeck_core::security::{Finding, Report};

    let mut panel = panel();
    sysdeck_panel::PanelView::handle_key(
        &mut panel,
        crossterm::event::KeyCode::Char('s'),
        sysdeck_panel::Focus::Work,
    );
    assert!(text(&mut panel, 100, 24).contains("Asking systemd"));
    let report = |unit: &str, exposure, open: Vec<Finding>| Report {
        unit: unit.into(),
        exposure,
        open,
        known: 5,
    };
    sysdeck_panel::PanelView::apply(
        &mut panel,
        Box::new(crate::job::Message::Audit(
            false,
            Ok(sysdeck_core::security::Audit {
                mac: sysdeck_core::security::mac::Mac::AppArmor,
                reports: vec![
                    report(
                        "leaky.service",
                        95,
                        vec![Finding {
                            name: "PrivateTmp",
                            weight: 10,
                        }],
                    ),
                    report("tight.service", 0, vec![]),
                ],
            }),
        )),
    );
    let screen = text(&mut panel, 100, 24);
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
