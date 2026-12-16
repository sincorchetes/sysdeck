use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{
    confirm::Confirm,
    raid::storage::{
        Action,
        tests::{array, member, world},
    },
};

fn screen(panel: &mut RaidPanel, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(panel, f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn ready(snapshot: crate::raid::model::Snapshot) -> RaidPanel {
    let mut panel = RaidPanel::new();
    panel.status = Load::Ready(snapshot);
    panel
}

#[test]
fn before_there_is_anything_it_says_it_is_looking() {
    let mut panel = RaidPanel::new();
    assert!(screen(&mut panel, 60, 3).contains("Looking for arrays"));
    panel.status = Load::Loading;
    assert!(screen(&mut panel, 60, 3).contains("Looking for arrays"));
}

#[test]
fn each_way_it_can_fail_is_said_and_an_empty_list_says_how_to_add() {
    let mut panel = RaidPanel::new();
    panel.status = Load::Failed(Trouble::NoService);
    assert!(screen(&mut panel, 70, 3).contains("UDisks2 is not running"));
    panel.status = Load::Failed(Trouble::other("boom"));
    assert!(screen(&mut panel, 70, 3).contains("could not be read: boom"));
    panel.status = Load::Ready(Default::default());
    assert!(screen(&mut panel, 70, 3).contains("Press n"));
}

#[test]
fn an_array_shows_its_level_size_state_and_what_it_is_doing() {
    let mut snapshot = world(true);
    snapshot.arrays[0].degraded = 1;
    snapshot.arrays[0].sync_action = "recover".into();
    snapshot.arrays[0].sync_permille = 421;
    let text = screen(&mut ready(snapshot), 100, 12);
    for wanted in [
        "Array",
        "Level",
        "Size",
        "State",
        "Working on",
        "data",
        "raid1",
        "1.0 GiB",
        "degraded (1)",
        "recover 42%",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn a_stopped_array_and_a_healthy_one_say_so_and_idle_is_not_work() {
    let text = screen(&mut ready(world(false)), 100, 12);
    assert!(text.contains("stopped") && !text.contains("idle"), "{text}");
    let healthy = screen(&mut ready(world(true)), 100, 12);
    assert!(healthy.contains("healthy") && !healthy.contains("idle") && !healthy.contains('%'));
}

#[test]
fn the_devices_of_the_array_under_the_cursor_are_listed_with_their_states() {
    let mut snapshot = world(true);
    let mut sick = member("sde", &["faulty"]);
    sick.read_errors = 5;
    snapshot.arrays[0].members.push(sick);
    let text = screen(&mut ready(snapshot), 100, 14);
    for wanted in [
        "/dev/md0",
        "(3 devices)",
        "/dev/sdc",
        "in_sync",
        "/dev/sdd",
        "spare",
        "/dev/sde",
        "faulty",
        "5 read errors",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn a_device_with_no_slot_has_a_dash() {
    let mut snapshot = world(true);
    snapshot.arrays[0].members[1].slot = -1;
    let text = screen(&mut ready(snapshot), 100, 14);
    let row = text.lines().find(|l| l.contains("/dev/sdd")).unwrap();
    assert!(row.contains(" -  "), "{row}");
}

#[test]
fn the_line_below_has_a_question_a_failure_news_or_work_in_that_order() {
    let mut panel = ready(world(true));
    panel.info = Some("Done.".into());
    assert!(screen(&mut panel, 100, 12).contains("Done."));
    panel.notice = Some("It failed.".into());
    let text = screen(&mut panel, 100, 12);
    assert!(text.contains("It failed.") && !text.contains("Done."));
    panel.confirm = Some(Confirm::yes(
        "Stop data? y: yes".into(),
        Action::Stop { array: "a".into() },
    ));
    let text = screen(&mut panel, 100, 12);
    assert!(text.contains("Stop data?") && !text.contains("It failed."));
    panel.confirm = Some(Confirm::typed(
        "x".into(),
        Action::Start { array: "a".into() },
        "q",
    ));
    panel.notice = None;
    panel.info = None;
    panel.pending = 1;
    assert!(screen(&mut panel, 100, 12).contains("Working..."));
}

#[test]
fn a_long_name_is_cut_with_a_mark() {
    let mut snapshot = world(true);
    snapshot.arrays[0].name = "n".repeat(60);
    let text = screen(&mut ready(snapshot), 100, 12);
    assert!(text.contains('\u{2026}') && !text.contains(&"n".repeat(60)));
    assert_eq!(fit("abcd", 4), "ab\u{2026} ");
    assert_eq!(fit("abc", 4), "abc ");
}

#[test]
fn an_array_without_a_name_is_shown_by_its_device() {
    let mut snapshot = world(true);
    snapshot.arrays[0].name = String::new();
    assert!(screen(&mut ready(snapshot), 100, 12).contains("/dev/md0"));
}

#[test]
fn only_the_row_under_the_cursor_has_the_mark() {
    let mut snapshot = world(true);
    let mut second = array(true, vec![]);
    second.path = "/org/freedesktop/UDisks2/mdraid/z".into();
    second.name = "zeta".into();
    snapshot.arrays.push(second);
    let mut panel = ready(snapshot);
    assert_eq!(screen(&mut panel, 100, 14).matches('\u{25b8}').count(), 1);
}

#[test]
fn a_device_shows_its_slot_and_a_spare_has_a_dash() {
    let mut snapshot = world(true);
    snapshot.arrays[0].members[0].slot = 0;
    snapshot.arrays[0].members[1].slot = -1;
    let text = screen(&mut ready(snapshot), 100, 14);
    let first = text.lines().find(|l| l.contains("/dev/sdc")).unwrap();
    let spare = text.lines().find(|l| l.contains("/dev/sdd")).unwrap();
    assert!(first.contains(" 0  ") && !first.contains(" -  "), "{first}");
    assert!(spare.contains(" -  ") && !spare.contains(" 0  "), "{spare}");
}

#[test]
fn a_device_without_errors_says_nothing_of_them() {
    let text = screen(&mut ready(world(true)), 100, 14);
    assert!(!text.contains("read errors"), "{text}");
}
