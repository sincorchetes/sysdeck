//! The key that starts a program on a chosen graphics card, and the choice that is kept.

use std::{fs, os::unix::fs::symlink, path::PathBuf};

use crossterm::event::{KeyEvent, KeyModifiers};
use sysdeck_core::app_gpu::AppGpu;

use super::tests::{key, press, sent, snapshot};
use super::*;
use crate::job::tests_support::Fake;

pub(super) const NVIDIA: &str = "0000:01:00.0";
pub(super) const AMD: &str = "0000:73:00.0";
const FIREFOX: &str = "desktop:org.mozilla.firefox.desktop";

/// A `/sys` with these cards, each as `(pci, vendor, driver)`.
pub(super) fn sys(name: &str, cards: &[(&str, &str, &str)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("sysdeck-apps-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (pci, vendor, driver) in cards {
        let device = root.join("bus/pci/devices").join(pci);
        fs::create_dir_all(&device).unwrap();
        fs::write(device.join("class"), "0x030000\n").unwrap();
        fs::write(device.join("vendor"), format!("{vendor}\n")).unwrap();
        symlink(
            format!("../../../bus/pci/drivers/{driver}"),
            device.join("driver"),
        )
        .unwrap();
    }
    root
}

pub(super) const BOTH: [(&str, &str, &str); 2] =
    [(NVIDIA, "0x10de", "nvidia"), (AMD, "0x1002", "amdgpu")];

/// A panel over this `/sys` with the cursor on Firefox, with these cards chosen already.
fn on_firefox(root: PathBuf, chosen: &[(&str, &str)]) -> AppsPanel {
    let mut snapshot = snapshot();
    for (app, pci) in chosen {
        snapshot.app_gpu.set(app, Some(pci));
    }
    let mut p = AppsPanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    p.sys_root = root;
    for _ in 0..8 {
        if p.launchable().is_some_and(|app| app.name == "Firefox") {
            return p;
        }
        press(&mut p, 'j');
    }
    panic!("Firefox is in the list");
}

fn firefox(gpu: Option<&str>) -> Request {
    Request::Act(Action::LaunchTransient {
        name: "Firefox".into(),
        program: "firefox".into(),
        args: vec!["--new-window".into()],
        gpu: gpu.map(str::to_owned),
    })
}

fn remember(gpu: Option<&str>) -> Request {
    Request::Act(Action::SetGpu {
        key: FIREFOX.into(),
        gpu: gpu.map(str::to_owned),
    })
}

#[test]
fn g_offers_the_cards_and_the_one_chosen_is_sent_with_the_launch() {
    let root = sys("two", &BOTH);
    let mut p = on_firefox(root.clone(), &[]);
    press(&mut p, 'g');
    assert!(p.modal.is_some() && p.captures_text());
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Enter);
    let _ = fs::remove_dir_all(root);
    assert!(p.modal.is_none());
    assert_eq!(sent(&mut p), [firefox(Some(AMD))]);
}

#[test]
fn the_first_choice_is_the_usual_card_and_escape_launches_nothing() {
    let root = sys("esc", &BOTH);
    let mut p = on_firefox(root.clone(), &[]);
    press(&mut p, 'g');
    key(&mut p, KeyCode::Esc);
    assert!(sent(&mut p).is_empty());
    press(&mut p, 'g');
    key(&mut p, KeyCode::Enter);
    let _ = fs::remove_dir_all(root);
    assert_eq!(sent(&mut p), [firefox(None)]);
}

#[test]
fn a_card_is_remembered_only_when_asked_and_the_usual_one_forgets_it() {
    let root = sys("remember", &BOTH);
    let mut p = on_firefox(root.clone(), &[]);
    press(&mut p, 'g');
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Tab);
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Enter);
    assert_eq!(
        sent(&mut p),
        [remember(Some(NVIDIA)), firefox(Some(NVIDIA))]
    );
    let mut kept = on_firefox(root.clone(), &[(FIREFOX, AMD)]);
    press(&mut kept, 'g');
    key(&mut kept, KeyCode::Left);
    key(&mut kept, KeyCode::Left);
    key(&mut kept, KeyCode::Tab);
    key(&mut kept, KeyCode::Right);
    key(&mut kept, KeyCode::Enter);
    let _ = fs::remove_dir_all(root);
    assert_eq!(sent(&mut kept), [remember(None), firefox(None)]);
}

#[test]
fn a_card_that_was_remembered_is_used_without_asking_and_is_the_one_offered() {
    let root = sys("saved", &BOTH);
    let mut p = on_firefox(root.clone(), &[(FIREFOX, AMD)]);
    key(&mut p, KeyCode::Enter);
    assert_eq!(sent(&mut p), [firefox(Some(AMD))]);
    press(&mut p, 'g');
    key(&mut p, KeyCode::Enter);
    let _ = fs::remove_dir_all(root);
    assert_eq!(
        sent(&mut p),
        [firefox(Some(AMD))],
        "the saved one is chosen"
    );
}

#[test]
fn a_remembered_card_that_is_not_there_any_more_means_the_usual_one() {
    let root = sys("gone", &BOTH[..1]);
    let mut p = on_firefox(root.clone(), &[(FIREFOX, AMD)]);
    key(&mut p, KeyCode::Enter);
    let _ = fs::remove_dir_all(root);
    assert_eq!(sent(&mut p), [firefox(None)]);
}

#[test]
fn with_one_card_there_is_nothing_to_choose() {
    let root = sys("one", &BOTH[..1]);
    let mut p = on_firefox(root.clone(), &[]);
    press(&mut p, 'g');
    let _ = fs::remove_dir_all(root);
    assert!(p.modal.is_none() && p.notice.as_ref().is_some_and(|(_, good)| !good));
    assert!(sent(&mut p).is_empty());
}

#[test]
fn a_running_unit_has_nothing_to_launch_on_a_card() {
    let mut p = AppsPanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot()))));
    p.sys_root = sys("running", &BOTH);
    assert!(
        p.launchable().is_none(),
        "the cursor starts on a running unit"
    );
    press(&mut p, 'g');
    assert!(p.modal.is_none());
    let _ = fs::remove_dir_all(&p.sys_root);
}

#[test]
fn the_launcher_takes_g_as_text_and_control_g_as_the_choice_of_card() {
    let root = sys("launcher", &BOTH);
    let mut p = on_firefox(root.clone(), &[]);
    p.show_compact();
    "fire".chars().for_each(|c| press(&mut p, c));
    assert!(p.modal.is_none(), "typed, not obeyed");
    let ctrl_g = KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL);
    p.handle_key_event(ctrl_g, Focus::Work);
    assert!(p.modal.is_some());
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Enter);
    let _ = fs::remove_dir_all(root);
    assert_eq!(sent(&mut p), [firefox(Some(NVIDIA))]);
}

#[test]
fn a_snapshot_without_choices_is_the_default() {
    assert!(AppGpu::default().is_unset());
    assert!(snapshot().app_gpu.is_unset());
}

#[test]
fn a_remembered_card_that_is_gone_is_said_with_the_launch_and_not_otherwise() {
    let root = sys("said", &BOTH[..1]);
    let mut p = on_firefox(root.clone(), &[(FIREFOX, AMD)]);
    key(&mut p, KeyCode::Enter);
    p.apply(Box::new(Message::Done(Ok(Outcome::Launched("u".into())))));
    let (said, good) = p.notice.clone().unwrap();
    assert!(
        good && said.contains("Started") && said.contains("not available"),
        "{said}"
    );
    let mut fine = on_firefox(root.clone(), &[]);
    key(&mut fine, KeyCode::Enter);
    fine.apply(Box::new(Message::Done(Ok(Outcome::Launched("u".into())))));
    let _ = fs::remove_dir_all(root);
    assert!(!fine.notice.unwrap().0.contains("not available"));
}
