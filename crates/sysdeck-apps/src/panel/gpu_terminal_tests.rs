//! A program that needs a terminal on a chosen graphics card: its command is asked for with
//! the variables of the card in front, and written in a tab of the Terminal.

use std::fs;

use super::{
    gpu_tests::{AMD, BOTH, NVIDIA, sys},
    tests::{key, press, sent, snapshot},
    *,
};
use crate::job::tests_support::Fake;

const BTOP: &str = "favorite:Btop";

/// A panel over this `/sys` with the cursor on Btop, which runs in a terminal.
fn on_btop(root: std::path::PathBuf, chosen: &[(&str, &str)]) -> AppsPanel {
    let mut snapshot = snapshot();
    for (app, pci) in chosen {
        snapshot.app_gpu.set(app, Some(pci));
    }
    let mut p = AppsPanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    p.sys_root = root;
    for _ in 0..8 {
        if p.launchable().is_some_and(|app| app.name == "Btop") {
            return p;
        }
        press(&mut p, 'j');
    }
    panic!("Btop is in the list");
}

#[test]
fn a_terminal_program_without_a_card_is_written_as_before() {
    let mut p = on_btop(sys("t-plain", &BOTH), &[]);
    key(&mut p, KeyCode::Enter);
    press(&mut p, 'y');
    assert_eq!(p.take_command().as_deref(), Some("btop --utf-force"));
}

#[test]
fn the_card_chosen_goes_in_front_of_the_command_after_a_yes() {
    let root = sys("t-chosen", &BOTH);
    let mut p = on_btop(root.clone(), &[]);
    press(&mut p, 'g');
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Enter);
    assert!(p.modal.is_some(), "it asks before writing");
    assert_eq!(p.take_command(), None, "nothing is written without the yes");
    press(&mut p, 'y');
    let _ = fs::remove_dir_all(root);
    assert_eq!(
        p.take_command().as_deref(),
        Some("DRI_PRIME=pci-0000_73_00_0 __GLX_VENDOR_LIBRARY_NAME=mesa btop --utf-force")
    );
    assert!(sent(&mut p).is_empty(), "no unit is started for it");
}

#[test]
fn nvidia_is_chosen_with_its_offload_variables_and_remembered() {
    let root = sys("t-nvidia", &BOTH);
    let mut p = on_btop(root.clone(), &[]);
    press(&mut p, 'g');
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Tab);
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Enter);
    press(&mut p, 'y');
    let _ = fs::remove_dir_all(root);
    let command = p.take_command().unwrap();
    assert!(
        command.starts_with("__NV_PRIME_RENDER_OFFLOAD=1 "),
        "{command}"
    );
    assert!(command.ends_with(" btop --utf-force"));
    assert_eq!(
        sent(&mut p),
        [Request::Act(Action::SetGpu {
            key: BTOP.into(),
            gpu: Some(NVIDIA.into())
        })]
    );
}

#[test]
fn a_remembered_card_is_used_by_enter_and_one_that_is_gone_is_not() {
    let root = sys("t-saved", &BOTH);
    let mut p = on_btop(root.clone(), &[(BTOP, AMD)]);
    key(&mut p, KeyCode::Enter);
    press(&mut p, 'y');
    assert!(
        p.take_command()
            .unwrap()
            .starts_with("DRI_PRIME=pci-0000_73_00_0 ")
    );
    let mut gone = on_btop(sys("t-gone", &BOTH[..1]), &[(BTOP, AMD)]);
    key(&mut gone, KeyCode::Enter);
    press(&mut gone, 'y');
    let _ = fs::remove_dir_all(root);
    assert_eq!(gone.take_command().as_deref(), Some("btop --utf-force"));
}

#[test]
fn a_no_writes_nothing() {
    let root = sys("t-no", &BOTH);
    let mut p = on_btop(root.clone(), &[(BTOP, AMD)]);
    key(&mut p, KeyCode::Enter);
    press(&mut p, 'n');
    let _ = fs::remove_dir_all(root);
    assert_eq!(p.take_command(), None);
}

#[test]
fn a_remembered_card_that_is_gone_is_said_after_the_start() {
    let mut p = on_btop(sys("t-said", &BOTH[..1]), &[(BTOP, AMD)]);
    key(&mut p, KeyCode::Enter);
    press(&mut p, 'y');
    let (said, good) = p.notice.clone().unwrap();
    assert!(
        good && said.contains("not available") && said.contains("Btop"),
        "{said}"
    );
    assert_eq!(p.gpu_gone, None, "said once");
}

#[test]
fn the_egl_vendor_of_the_card_is_written_in_front_of_the_command_too() {
    let root = sys("t-egl", &BOTH);
    let egl = root.join("egl_vendor.d");
    fs::create_dir_all(&egl).unwrap();
    for file in ["10_nvidia.json", "50_mesa.json"] {
        fs::write(egl.join(file), "{}").unwrap();
    }
    let mut p = on_btop(root.clone(), &[(BTOP, NVIDIA)]);
    p.egl_dirs = vec![egl.clone()];
    key(&mut p, KeyCode::Enter);
    press(&mut p, 'y');
    let command = p.take_command().unwrap();
    let _ = fs::remove_dir_all(root);
    assert!(
        command.contains(&format!(
            "__EGL_VENDOR_LIBRARY_FILENAMES={}/10_nvidia.json btop",
            egl.display()
        )),
        "{command}"
    );
    assert!(command.starts_with("__NV_PRIME_RENDER_OFFLOAD=1 "));
}
