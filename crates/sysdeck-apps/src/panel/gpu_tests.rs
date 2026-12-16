//! The key that starts a program on a chosen graphics card.

use std::{fs, os::unix::fs::symlink, path::PathBuf};

use super::tests::{key, press, sent, snapshot};
use super::*;
use crate::job::tests_support::Fake;

/// A `/sys` with these cards, each as `(pci, vendor, driver)`.
fn sys(name: &str, cards: &[(&str, &str, &str)]) -> PathBuf {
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

const BOTH: [(&str, &str, &str); 2] = [
    ("0000:01:00.0", "0x10de", "nvidia"),
    ("0000:73:00.0", "0x1002", "amdgpu"),
];

fn on_firefox(root: PathBuf) -> AppsPanel {
    let mut p = AppsPanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot()))));
    p.sys_root = root;
    while p.launchable().is_none_or(|(name, ..)| name != "Firefox") {
        let before = p.cursor();
        press(&mut p, 'j');
        assert_ne!(before, p.cursor(), "Firefox is in the list");
    }
    p
}

#[test]
fn g_offers_the_cards_and_the_one_chosen_is_sent_with_the_launch() {
    let root = sys("two", &BOTH);
    let mut p = on_firefox(root.clone());
    press(&mut p, 'g');
    assert!(p.modal.is_some() && p.captures_text());
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Enter);
    let _ = fs::remove_dir_all(root);
    assert!(p.modal.is_none());
    assert_eq!(
        sent(&mut p),
        [Request::Act(Action::LaunchTransient {
            name: "Firefox".into(),
            program: "firefox".into(),
            args: vec!["--new-window".into()],
            gpu: Some("0000:73:00.0".into()),
        })]
    );
}

#[test]
fn the_first_card_is_the_one_offered_and_escape_launches_nothing() {
    let root = sys("esc", &BOTH);
    let mut p = on_firefox(root.clone());
    press(&mut p, 'g');
    key(&mut p, KeyCode::Esc);
    press(&mut p, 'g');
    key(&mut p, KeyCode::Enter);
    let _ = fs::remove_dir_all(root);
    let requests = sent(&mut p);
    let [Request::Act(Action::LaunchTransient { gpu, .. })] = requests.as_slice() else {
        panic!("one launch");
    };
    assert_eq!(gpu.as_deref(), Some("0000:01:00.0"));
}

#[test]
fn with_one_card_or_a_terminal_program_there_is_nothing_to_choose() {
    let root = sys("one", &BOTH[..1]);
    let mut p = on_firefox(root.clone());
    press(&mut p, 'g');
    assert!(p.modal.is_none() && p.notice.as_ref().is_some_and(|(_, good)| !good));
    let mut both = on_firefox(sys("terminal", &BOTH));
    key(&mut both, KeyCode::Home);
    for _ in 0..8 {
        if both
            .launchable()
            .is_some_and(|(_, _, _, terminal)| terminal)
        {
            break;
        }
        press(&mut both, 'j');
    }
    assert!(
        both.launchable()
            .is_some_and(|(_, _, _, terminal)| terminal)
    );
    press(&mut both, 'g');
    let _ = fs::remove_dir_all(root);
    assert!(both.modal.is_none() && both.notice.is_some());
    assert!(sent(&mut both).is_empty() && sent(&mut p).is_empty());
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
