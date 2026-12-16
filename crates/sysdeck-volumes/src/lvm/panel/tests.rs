use super::*;
use crate::{
    job::tests::Fake,
    lvm::storage::{
        GroupGuard,
        tests::{GROUP, pin, world},
    },
};

fn panel_over(snapshot: Snapshot) -> LvmPanel {
    let mut panel = LvmPanel::with(Fake::<Snapshot, Action>::new(vec![Ok(snapshot.clone())]));
    panel.status = Load::Ready(snapshot);
    panel
}

/// The panel at the line `at` of the list: 0 the group, 1 `root`, 2 `home`, 3 and 4 devices.
pub(crate) fn at(snapshot: Snapshot, line: usize) -> LvmPanel {
    let mut panel = panel_over(snapshot);
    for _ in 0..line {
        press(&mut panel, KeyCode::Char('j'));
    }
    panel
}

pub(crate) fn press(panel: &mut LvmPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

pub(crate) fn key(panel: &mut LvmPanel, c: char) {
    press(panel, KeyCode::Char(c));
}

pub(crate) fn type_in(panel: &mut LvmPanel, text: &str) {
    text.chars().for_each(|c| key(panel, c));
}

pub(crate) fn sent(panel: &mut LvmPanel) -> Vec<Action> {
    let rx = panel.waiting.as_mut().expect("the job was not started");
    let mut all = Vec::new();
    while let Ok(action) = rx.try_recv() {
        all.push(action);
    }
    all
}

#[test]
fn the_tab_is_named_and_starts_its_job_once() {
    let mut panel = LvmPanel::new();
    assert_eq!(
        (panel.id(), panel.title().as_ref(), panel.icon()),
        ("lvm", "LVM", "\u{f0c9}")
    );
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
    assert_eq!(panel.status, Load::Loading);
    assert!(panel.help().contains("n: new group") && !panel.shortcuts().is_empty());
}

#[test]
fn keys_that_are_not_for_the_work_area_do_nothing() {
    let mut panel = at(world(), 0);
    assert!(
        panel
            .handle_key(KeyCode::Char('x'), Focus::Sidebar)
            .is_empty()
    );
    assert!(!panel.captures_text());
}

#[test]
fn the_cursor_goes_down_the_groups_volumes_and_devices_and_stays_on_its_line() {
    let mut panel = at(world(), 0);
    assert_eq!(panel.cursor(), 0);
    for expected in [1, 2, 3, 4, 4] {
        press(&mut panel, KeyCode::Down);
        assert_eq!(panel.cursor(), expected);
    }
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.current(), Some(Row::Volume(0, 1)));
    panel.status = Load::Ready(Snapshot::default());
    press(&mut panel, KeyCode::Char('j'));
    for c in "navzpsmrx".chars() {
        key(&mut panel, c);
    }
    assert!(sent(&mut panel).is_empty() && !panel.captures_text());
}

#[test]
fn a_free_disk_is_added_to_the_group_under_the_cursor() {
    let mut panel = at(world(), 0);
    key(&mut panel, 'a');
    assert!(panel.captures_text());
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Action::AddDevice {
            group: GROUP.into(),
            member: pin("sdc")
        }]
    );
    let mut none = at(world(), 0);
    if let Load::Ready(s) = &mut none.status {
        s.blocks.0.retain(|b| b.device == "/dev/dm_root");
    }
    key(&mut none, 'a');
    assert!(!none.captures_text() && none.notice.as_ref().unwrap().contains("free disk"));
}

#[test]
fn the_face_of_a_volume_is_never_offered_as_a_free_disk() {
    let mut panel = at(world(), 0);
    key(&mut panel, 'n');
    let Some(Form::NewGroup { candidates, .. }) = &panel.form else {
        panic!("a new group");
    };
    let devices: Vec<_> = candidates.iter().map(|(p, _)| p.device.as_str()).collect();
    assert_eq!(devices, ["/dev/sdc", "/dev/sdd"]);
}

#[test]
fn a_new_group_asks_to_type_its_name_before_anything_is_erased() {
    let mut panel = at(world(), 3);
    key(&mut panel, 'n');
    type_in(&mut panel, "fresh");
    press(&mut panel, KeyCode::Tab);
    key(&mut panel, ' ');
    press(&mut panel, KeyCode::Tab);
    key(&mut panel, ' ');
    press(&mut panel, KeyCode::Enter);
    assert!(panel.captures_text() && sent(&mut panel).is_empty());
    type_in(&mut panel, "fresh");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Action::CreateGroup {
            name: "fresh".into(),
            members: vec![pin("sdc"), pin("sdd")]
        }]
    );
}

#[test]
fn a_new_group_needs_a_name_and_a_disk_and_a_wrong_name_does_nothing() {
    let mut panel = at(world(), 0);
    key(&mut panel, 'n');
    press(&mut panel, KeyCode::Enter);
    assert!(panel.captures_text(), "no name");
    type_in(&mut panel, "x");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.captures_text(), "no disks");
    press(&mut panel, KeyCode::Tab);
    key(&mut panel, ' ');
    press(&mut panel, KeyCode::Enter);
    type_in(&mut panel, "y");
    press(&mut panel, KeyCode::Enter);
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
    assert!(panel.notice.as_ref().unwrap().contains("Nothing was done"));
}

#[test]
fn a_volume_is_made_with_a_name_and_a_size_that_may_be_max() {
    let mut panel = at(world(), 0);
    key(&mut panel, 'v');
    type_in(&mut panel, "data");
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, "max");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Action::CreateVolume {
            group: GROUP.into(),
            name: "data".into(),
            size: 170
        }]
    );
    let mut bad = at(world(), 0);
    key(&mut bad, 'v');
    type_in(&mut bad, "data");
    press(&mut bad, KeyCode::Tab);
    type_in(&mut bad, "lots");
    press(&mut bad, KeyCode::Enter);
    assert!(bad.captures_text(), "not a size");
    let mut nameless = at(world(), 0);
    key(&mut nameless, 'v');
    press(&mut nameless, KeyCode::Enter);
    assert!(nameless.captures_text(), "no name");
}

#[test]
fn a_group_is_deleted_by_typing_its_name_and_pins_its_uuid() {
    let mut panel = at(world(), 0);
    key(&mut panel, 'x');
    type_in(&mut panel, "a");
    press(&mut panel, KeyCode::Enter);
    let delete = Action::DeleteGroup {
        group: GROUP.into(),
        guard: GroupGuard {
            uuid: "vg-a".into(),
        },
    };
    assert_eq!(sent(&mut panel), [delete]);
}

#[test]
fn a_key_that_is_not_for_the_line_does_nothing() {
    for (line, c) in [
        (0, 'z'),
        (0, 's'),
        (1, 'a'),
        (1, 'r'),
        (3, 'v'),
        (3, 'x'),
        (2, 'm'),
    ] {
        let mut panel = at(world(), line);
        key(&mut panel, c);
        assert!(
            !panel.captures_text() && sent(&mut panel).is_empty(),
            "{c} on {line}"
        );
    }
}

#[test]
fn what_the_job_says_is_shown() {
    let mut panel = LvmPanel::with(Fake::<Snapshot, Action>::new(vec![Ok(world())]));
    panel.apply(Box::new(Message::State(Ok(world()))));
    assert!(matches!(panel.status, Load::Ready(_)));
    panel.apply(Box::new(Message::<Snapshot>::State(Err(
        Trouble::NoService,
    ))));
    assert_eq!(panel.status, Load::Failed(Trouble::NoService));
    panel.pending = 2;
    panel.apply(Box::new(Message::<Snapshot>::Done(Ok(()))));
    assert_eq!((panel.pending, panel.info.as_deref()), (1, Some("Done.")));
    panel.apply(Box::new(Message::<Snapshot>::Done(Err(Trouble::other(
        "not allowed",
    )))));
    assert_eq!(
        (panel.pending, panel.notice.as_deref()),
        (0, Some("not allowed"))
    );
    panel.apply(Box::new("something else"));
    assert!(words(&Trouble::NoService).contains("UDisks2 is not running"));
}

#[test]
fn a_full_queue_says_it_is_busy() {
    let mut panel = at(world(), 2);
    for _ in 0..=QUEUED {
        key(&mut panel, 's');
    }
    assert_eq!(panel.pending, QUEUED);
    assert!(panel.notice.is_some());
}
