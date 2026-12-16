use super::*;
use crate::{
    job::tests::Fake,
    raid::storage::{
        ArrayGuard, SyncAction,
        tests::{ARRAY, block, pin, world},
    },
};

fn panel_over(snapshot: Snapshot) -> RaidPanel {
    let mut panel = RaidPanel::with(Fake::<Snapshot, Action>::new(vec![Ok(snapshot.clone())]));
    panel.status = Load::Ready(snapshot);
    panel
}

fn running() -> RaidPanel {
    panel_over(world(true))
}

fn stopped() -> RaidPanel {
    panel_over(world(false))
}

pub(crate) fn press(panel: &mut RaidPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

fn type_in(panel: &mut RaidPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

fn sent(panel: &mut RaidPanel) -> Vec<Action> {
    let rx = panel.waiting.as_mut().expect("the job was not started");
    let mut all = Vec::new();
    while let Ok(action) = rx.try_recv() {
        all.push(action);
    }
    all
}

#[test]
fn the_tab_is_named_and_starts_its_job_once() {
    let mut panel = RaidPanel::new();
    assert_eq!((panel.id(), panel.title().as_ref()), ("raid", "RAID"));
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
    assert_eq!(panel.status, Load::Loading);
    assert!(panel.help().contains("s: start or stop"));
    assert!(!panel.shortcuts().is_empty());
}

#[test]
fn keys_that_are_not_for_the_work_area_do_nothing() {
    let mut panel = running();
    assert!(
        panel
            .handle_key(KeyCode::Char('x'), Focus::Sidebar)
            .is_empty()
    );
    assert!(!panel.captures_text());
}

#[test]
fn a_stopped_array_is_started_at_once_and_a_running_one_asks_first() {
    let mut stopped = stopped();
    press(&mut stopped, KeyCode::Char('s'));
    assert_eq!(
        sent(&mut stopped),
        [Action::Start {
            array: ARRAY.into()
        }]
    );
    let mut running = running();
    press(&mut running, KeyCode::Char('s'));
    assert!(running.captures_text() && sent(&mut running).is_empty());
    press(&mut running, KeyCode::Char('n'));
    assert!(!running.captures_text() && sent(&mut running).is_empty());
    press(&mut running, KeyCode::Char('s'));
    press(&mut running, KeyCode::Char('y'));
    assert_eq!(
        sent(&mut running),
        [Action::Stop {
            array: ARRAY.into()
        }]
    );
    assert_eq!(running.pending, 1);
}

#[test]
fn a_check_is_asked_of_a_running_array_by_choice() {
    let mut panel = running();
    press(&mut panel, KeyCode::Char('c'));
    assert!(panel.captures_text());
    press(&mut panel, KeyCode::Right);
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Action::Sync {
            array: ARRAY.into(),
            action: SyncAction::Repair
        }]
    );
    let mut idle = stopped();
    press(&mut idle, KeyCode::Char('c'));
    assert!(!idle.captures_text() && idle.notice.is_some());
}

#[test]
fn a_free_disk_is_added_as_chosen_and_none_free_says_so() {
    let mut panel = running();
    press(&mut panel, KeyCode::Char('a'));
    press(&mut panel, KeyCode::Right);
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Action::AddMember {
            array: ARRAY.into(),
            member: pin("sdb")
        }]
    );
    let mut none = running();
    if let Load::Ready(s) = &mut none.status {
        s.blocks.0.retain(|b| b.device == "/dev/md0");
    }
    press(&mut none, KeyCode::Char('a'));
    assert!(!none.captures_text() && none.notice.as_ref().unwrap().contains("free disk"));
    let mut idle = stopped();
    press(&mut idle, KeyCode::Char('a'));
    assert!(idle.notice.as_ref().unwrap().contains("not running"));
}

#[test]
fn a_failed_or_spare_disk_is_taken_out_and_a_healthy_one_is_not_offered() {
    let mut panel = running();
    press(&mut panel, KeyCode::Char('r'));
    assert!(panel.captures_text());
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Action::RemoveMember {
            array: ARRAY.into(),
            block: block("sdd", 0).path
        }]
    );
    let mut healthy = running();
    if let Load::Ready(s) = &mut healthy.status {
        s.arrays[0].members.retain(|m| !m.is_spare());
    }
    press(&mut healthy, KeyCode::Char('r'));
    assert!(
        !healthy.captures_text() && healthy.notice.as_ref().unwrap().contains("failed or spare")
    );
}

fn make_two_disk_mirror(panel: &mut RaidPanel, name: &str) {
    press(panel, KeyCode::Char('n'));
    press(panel, KeyCode::Tab);
    type_in(panel, name);
    press(panel, KeyCode::Tab);
    press(panel, KeyCode::Tab);
    press(panel, KeyCode::Char(' '));
    press(panel, KeyCode::Tab);
    press(panel, KeyCode::Char(' '));
    press(panel, KeyCode::Enter);
}

#[test]
fn a_new_array_asks_to_type_its_name_before_anything_is_erased() {
    let mut panel = running();
    make_two_disk_mirror(&mut panel, "scratch");
    assert!(panel.captures_text() && sent(&mut panel).is_empty());
    type_in(&mut panel, "scratch");
    press(&mut panel, KeyCode::Enter);
    let create = Action::Create {
        level: "raid1".into(),
        name: "scratch".into(),
        chunk_kib: 0,
        members: vec![pin("sda"), pin("sdb")],
    };
    assert_eq!(sent(&mut panel), [create]);
}

#[test]
fn a_name_that_is_not_the_one_asked_for_does_nothing() {
    let mut panel = running();
    make_two_disk_mirror(&mut panel, "scratch");
    type_in(&mut panel, "scratsh");
    press(&mut panel, KeyCode::Enter);
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
    assert!(panel.notice.as_ref().unwrap().contains("Nothing was done"));
}

#[test]
fn a_new_array_needs_a_name_and_enough_disks() {
    let mut panel = running();
    press(&mut panel, KeyCode::Char('n'));
    press(&mut panel, KeyCode::Enter);
    assert!(panel.captures_text(), "no name: the box stays");
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, "x");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.captures_text(), "no disks: the box stays");
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
}

#[test]
fn deleting_asks_for_the_name_of_the_array_and_pins_it() {
    let mut panel = running();
    press(&mut panel, KeyCode::Char('x'));
    assert!(panel.captures_text());
    type_in(&mut panel, "data");
    press(&mut panel, KeyCode::Enter);
    let delete = Action::Delete {
        array: ARRAY.into(),
        guard: ArrayGuard {
            uuid: "u-1".into(),
            level: "raid1".into(),
        },
    };
    assert_eq!(sent(&mut panel), [delete]);
    let mut wrong = running();
    press(&mut wrong, KeyCode::Char('x'));
    type_in(&mut wrong, "nope");
    press(&mut wrong, KeyCode::Enter);
    assert!(sent(&mut wrong).is_empty() && wrong.notice.is_some());
}

#[test]
fn the_cursor_moves_between_arrays_and_stays_on_its_own() {
    let mut panel = running();
    let mut second = panel.arrays()[0].clone();
    second.path = "/org/freedesktop/UDisks2/mdraid/r2".into();
    second.name = "zeta".into();
    if let Load::Ready(s) = &mut panel.status {
        s.arrays.push(second);
    }
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.current().unwrap().name, "zeta");
    press(&mut panel, KeyCode::Down);
    assert_eq!(panel.current().unwrap().name, "zeta");
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.current().unwrap().name, "data");
    let mut none = panel_over(Snapshot::default());
    press(&mut none, KeyCode::Char('j'));
    for key in "scarnx".chars() {
        press(&mut none, KeyCode::Char(key));
    }
    assert!(sent(&mut none).is_empty() || none.pending == 0);
}

#[test]
fn what_the_job_says_is_shown() {
    let mut panel = RaidPanel::with(Fake::<Snapshot, Action>::new(vec![Ok(world(true))]));
    panel.apply(Box::new(Said::State(Ok(world(true)))));
    assert!(matches!(panel.status, Load::Ready(_)));
    panel.apply(Box::new(Said::<Snapshot>::State(Err(Trouble::NoService))));
    assert_eq!(panel.status, Load::Failed(Trouble::NoService));
    panel.pending = 2;
    panel.apply(Box::new(Said::<Snapshot>::Done(Ok(()))));
    assert_eq!((panel.pending, panel.info.as_deref()), (1, Some("Done.")));
    panel.apply(Box::new(Said::<Snapshot>::Done(Err(Trouble::other(
        "not allowed",
    )))));
    assert_eq!(
        (panel.pending, panel.notice.as_deref()),
        (0, Some("not allowed"))
    );
    panel.apply(Box::new("something else"));
    assert_eq!(panel.pending, 0);
}

#[test]
fn a_full_queue_says_it_is_busy() {
    let mut panel = stopped();
    for _ in 0..=QUEUED {
        press(&mut panel, KeyCode::Char('s'));
    }
    assert_eq!(panel.pending, QUEUED);
    assert!(panel.notice.is_some());
}

#[test]
fn what_is_said_about_a_trouble_is_in_the_words_of_the_user() {
    assert!(words(&Trouble::NoService).contains("UDisks2 is not running"));
    assert_eq!(words(&Trouble::other("because")), "because");
}

#[test]
fn the_tab_has_its_icon_and_its_help() {
    let panel = RaidPanel::new();
    assert_eq!(panel.icon(), "\u{f0a0}");
    assert_eq!(panel.title(), "RAID");
    assert!(panel.help().contains("j/k: select") && panel.help().contains("n: new"));
}
