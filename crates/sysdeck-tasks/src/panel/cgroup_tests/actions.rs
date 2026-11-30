//! Acting on a process from the tree: its detail, the menu of signals, the menu of
//! nicenesses.

use std::sync::{Arc, Mutex};

use sysdeck_core::host::{
    priority::{Nice, PriorityError},
    signal::{Signal, SignalError},
};

use super::*;
use crate::signals::{SignalSender, Target};

type Sent = Arc<Mutex<Vec<(Target, Signal)>>>;
type Set = Arc<Mutex<Vec<(Target, Nice)>>>;

struct FakeSender(Sent);

impl SignalSender for FakeSender {
    fn send(&self, target: &Target, signal: Signal) -> Result<(), SignalError> {
        self.0.lock().unwrap().push((target.clone(), signal));
        Ok(())
    }
}

struct FakeSetter(Set);

impl NiceSetter for FakeSetter {
    fn set(&self, target: &Target, nice: Nice) -> Result<(), PriorityError> {
        self.0.lock().unwrap().push((target.clone(), nice));
        Ok(())
    }
}

/// The tree with processes in, the highlight on `pid 9` (`sshd`), and fakes that record
/// what is sent or set instead of touching the kernel.
fn on_sshd() -> (TasksPanel, Sent, Set) {
    let mut panel = panel();
    with_processes(&mut panel);
    press(&mut panel, &[KeyCode::Char('j'); 3]);
    assert_eq!(shown(&panel)[panel.cgroups.selected], "pid 9");
    let (sent, set) = (Sent::default(), Set::default());
    panel.sender = Box::new(FakeSender(sent.clone()));
    panel.nice_setter = Box::new(FakeSetter(set.clone()));
    (panel, sent, set)
}

#[test]
fn enter_on_a_process_opens_its_detail_and_enter_closes_it() {
    let (mut panel, _sent, _set) = on_sshd();

    press(&mut panel, &[KeyCode::Enter]);

    assert_eq!(
        panel.processes.detail.as_ref().unwrap().latest.process.pid,
        9
    );
    assert!(panel.captures_text(), "the back keys are the detail's now");
    assert!(render(&mut panel).contains("Process 9: sshd"));

    press(&mut panel, &[KeyCode::Enter]);
    assert!(panel.processes.detail.is_none());
    assert_eq!(panel.view, View::Cgroups, "back to the tree");
}

#[test]
fn enter_on_a_cgroup_still_folds_it() {
    let (mut panel, _sent, _set) = on_sshd();
    press(&mut panel, &[KeyCode::Char('k'), KeyCode::Enter]); // sshd.service

    assert!(panel.processes.detail.is_none());
    assert_eq!(shown(&panel).len(), 5, "its process is folded away");
}

#[test]
fn k_opens_the_menu_of_signals_for_the_process_and_a_signal_goes_to_it() {
    let (mut panel, sent, _set) = on_sshd();

    press(&mut panel, &[KeyCode::Char('K')]);

    assert_eq!(panel.processes.menu.as_ref().unwrap().target.pid, 9);
    assert!(panel.captures_text());
    assert!(render(&mut panel).contains("Send a signal to 9 (sshd)"));

    press(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]); // SIGTERM, confirmed
    let sent = sent.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].0.pid, sent[0].1), (9, Signal::Term));
    drop(sent);
    assert!(render(&mut panel).contains("SIGTERM sent to 9 (sshd)"));
}

#[test]
fn n_opens_the_menu_of_nicenesses_for_the_process_and_a_niceness_is_set_on_it() {
    let (mut panel, _sent, set) = on_sshd();

    press(&mut panel, &[KeyCode::Char('N')]);

    assert_eq!(panel.processes.nice_menu.as_ref().unwrap().target.pid, 9);
    assert!(render(&mut panel).contains("Set the priority of 9 (sshd)"));

    press(&mut panel, &[KeyCode::Down; 5]); // 5
    press(&mut panel, &[KeyCode::Enter]);
    let set = set.lock().unwrap();
    assert_eq!(set.len(), 1);
    assert_eq!((set[0].0.pid, set[0].1.value()), (9, 5));
    drop(set);
    assert!(render(&mut panel).contains("Niceness of 9 (sshd) set to 5"));
}

#[test]
fn the_menus_need_a_process_a_cgroup_has_none() {
    let (mut panel, _sent, _set) = on_sshd();
    press(&mut panel, &[KeyCode::Char('k')]); // sshd.service

    press(&mut panel, &[KeyCode::Char('K'), KeyCode::Char('N')]);

    assert!(panel.processes.menu.is_none());
    assert!(panel.processes.nice_menu.is_none());
    assert!(!panel.captures_text());
}

#[test]
fn what_came_of_an_action_goes_away_with_the_next_key() {
    let (mut panel, _sent, _set) = on_sshd();
    press(
        &mut panel,
        &[KeyCode::Char('K'), KeyCode::Enter, KeyCode::Char('y')],
    );
    assert!(panel.processes.outcome.is_some());

    press(&mut panel, &[KeyCode::Char('j')]);

    assert!(panel.processes.outcome.is_none());
}

#[test]
fn the_back_keys_close_a_menu_and_leave_the_tree_as_it_was() {
    let (mut panel, sent, _set) = on_sshd();
    let before = panel.cgroups.selected;

    press(&mut panel, &[KeyCode::Char('K'), KeyCode::Esc]);

    assert!(panel.processes.menu.is_none());
    assert!(sent.lock().unwrap().is_empty());
    assert_eq!(panel.cgroups.selected, before);
    assert_eq!(panel.view, View::Cgroups);
}
