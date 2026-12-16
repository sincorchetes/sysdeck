use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{
    confirm::Confirm,
    lvm::storage::{Action, tests::world},
};
use sysdeck_panel::PanelView;

fn screen(panel: &mut LvmPanel, width: u16, height: u16) -> String {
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

fn ready(snapshot: Snapshot) -> LvmPanel {
    let mut panel = LvmPanel::new();
    panel.status = Load::Ready(snapshot);
    panel
}

#[test]
fn before_there_is_anything_it_says_it_is_looking() {
    let mut panel = LvmPanel::new();
    assert!(screen(&mut panel, 70, 3).contains("Looking for volume groups"));
    panel.status = Load::Loading;
    assert!(screen(&mut panel, 70, 3).contains("Looking for volume groups"));
}

#[test]
fn each_way_it_can_fail_is_said_and_an_empty_list_says_how_to_add() {
    let mut panel = LvmPanel::new();
    panel.status = Load::Failed(Trouble::NoService);
    assert!(screen(&mut panel, 70, 3).contains("UDisks2 is not running"));
    panel.status = Load::Failed(Trouble::other("boom"));
    assert!(screen(&mut panel, 70, 3).contains("could not be read: boom"));
    panel.status = Load::Ready(Snapshot::default());
    assert!(screen(&mut panel, 70, 3).contains("Press n"));
}

#[test]
fn the_groups_volumes_and_devices_are_listed_with_their_sizes_and_states() {
    let text = screen(&mut ready(world()), 110, 12);
    for wanted in [
        "Group, volume or device",
        "Size",
        "Free",
        "State",
        "a ",
        "2 devices",
        "root",
        "active",
        "home",
        "inactive",
        "/dev/sda1",
        "30 B used",
        "/dev/sdb1",
        "0 B used",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn a_group_with_missing_devices_and_a_volume_that_is_not_plain_say_so() {
    let mut snapshot = world();
    snapshot.groups[0].missing = 2;
    snapshot.groups[0].volumes[1].kind = "pool".into();
    let text = screen(&mut ready(snapshot), 110, 12);
    assert!(
        text.contains("missing devices: 2") && text.contains("pool"),
        "{text}"
    );
    assert!(!text.contains("2 devices"));
}

#[test]
fn the_line_below_has_a_question_a_failure_news_or_work_in_that_order() {
    let mut panel = ready(world());
    panel.info = Some("Done.".into());
    assert!(screen(&mut panel, 110, 12).contains("Done."));
    panel.notice = Some("It failed.".into());
    let text = screen(&mut panel, 110, 12);
    assert!(text.contains("It failed.") && !text.contains("Done."));
    panel.confirm = Some(Confirm::yes(
        "Deactivate root? y: yes".into(),
        Action::Activate { volume: "v".into() },
    ));
    let text = screen(&mut panel, 110, 12);
    assert!(text.contains("Deactivate root?") && !text.contains("It failed."));
    panel.confirm = None;
    panel.notice = None;
    panel.info = None;
    panel.pending = 1;
    assert!(screen(&mut panel, 110, 12).contains("Working..."));
}

#[test]
fn a_long_name_is_cut_with_a_mark_and_only_the_cursor_row_has_the_mark() {
    let mut snapshot = world();
    snapshot.groups[0].volumes[0].name = "n".repeat(60);
    let text = screen(&mut ready(snapshot), 110, 12);
    assert!(text.contains('\u{2026}') && !text.contains(&"n".repeat(60)));
    assert_eq!(text.matches('\u{25b8}').count(), 1);
    assert_eq!(fit("abcd", 4), "ab\u{2026} ");
    assert_eq!(fit("abc", 4), "abc ");
}

#[test]
fn the_list_scrolls_to_keep_the_cursor_in_view() {
    let mut snapshot = world();
    for n in 0..30 {
        let mut lv = snapshot.groups[0].volumes[1].clone();
        lv.name = format!("v{n:02}");
        lv.path = format!("{}{n}", lv.path);
        snapshot.groups[0].volumes.push(lv);
    }
    let mut panel = ready(snapshot);
    for _ in 0..25 {
        panel.handle_key(KeyCode::Char('j'), sysdeck_panel::Focus::Work);
    }
    let text = screen(&mut panel, 110, 8);
    assert!(text.contains("v22") && !text.contains("root"), "{text}");
}
