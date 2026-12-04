//! Installing a package file.

use crossterm::event::KeyCode;
use sysdeck_packagekit::{Details, Exit, Finished};
use sysdeck_panel::PanelView;

use super::*;
use crate::{
    act::{Act, PackageFile},
    testing::{press, ready, sent},
};

const PATH: &str = "/tmp/a.deb";

fn finished(exit: Exit) -> Message {
    Message::Done(Ok(Finished { exit, error: None }))
}

/// A panel that has installed, with only trusted packages, a file that nothing signs.
fn refused_as_unsigned() -> PackagesPanel {
    let mut panel = ready(FEDORA);
    panel.stage = Stage::ReadingFile(PATH.into());
    panel.apply(Box::new(Message::File {
        path: PATH.into(),
        result: Ok((None, Details::default())),
    }));
    let act = match sent(&mut panel).as_slice() {
        [Request::Plan(act)] => act.clone(),
        other => panic!("a plan was expected: {other:?}"),
    };
    assert!(matches!(&act, Act::File(f) if f.trusted && f.name == "a.deb"));
    panel.apply(Box::new(Message::Plan {
        act: act.clone(),
        result: Ok(vec![]),
    }));
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(sent(&mut panel), [Request::Apply(act)]);
    panel.apply(Box::new(finished(Exit::NeedUntrusted)));
    assert!(matches!(panel.stage, Stage::Untrusted(..)) && panel.captures_text());
    panel
}

#[test]
fn an_unsigned_file_needs_y_and_then_enter() {
    for wrong in ["n", ""] {
        let mut panel = refused_as_unsigned();
        typed(&mut panel, wrong);
        press(&mut panel, KeyCode::Enter);
        assert!(
            sent(&mut panel).is_empty() && panel.stage == Stage::Idle,
            "{wrong}"
        );
    }
    let mut panel = refused_as_unsigned();
    typed(&mut panel, "y");
    assert!(sent(&mut panel).is_empty(), "a y alone installs nothing");
    press(&mut panel, KeyCode::Enter);
    assert!(matches!(
        sent(&mut panel).as_slice(),
        [Request::Apply(Act::File(PackageFile {
            trusted: false,
            ..
        }))]
    ));
}

#[test]
fn a_declarative_system_installs_no_file() {
    let mut panel = ready("nixos;26.05;x86_64");
    press(&mut panel, KeyCode::Char('f'));
    assert!(panel.file_box.is_none() && sent(&mut panel).is_empty());
}

#[test]
fn with_pacman_the_command_is_written_and_an_old_complaint_goes() {
    let mut panel = ready(FEDORA);
    panel.daemon.as_mut().unwrap().backend = "alpm".into();
    press(&mut panel, KeyCode::Char('f'));
    typed(&mut panel, "nothing");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.file_box.as_ref().unwrap().problem.is_some());
    press(&mut panel, KeyCode::Backspace);
    assert!(panel.file_box.as_ref().unwrap().problem.is_none());

    // A file of root that nobody else can write, under a name pacman would take.
    let file = std::env::temp_dir().join(format!("a-1:{}.pkg.tar.zst", std::process::id()));
    std::fs::write(&file, "x").unwrap();
    panel.file_box.as_mut().unwrap().typed = file.to_str().unwrap().into();
    press(&mut panel, KeyCode::Enter);
    std::fs::remove_file(&file).unwrap();
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(
        panel.take_command(),
        Some(format!("sudo pacman -U {}", file.display()))
    );
    assert!(sent(&mut panel).is_empty(), "PackageKit is asked nothing");
}

#[test]
fn a_file_handed_over_waits_for_packagekit_and_then_is_read() {
    let file = std::env::temp_dir().join(format!("sysdeck-hand-{}.rpm", std::process::id()));
    std::fs::write(&file, "x").unwrap();
    let path = file.to_str().unwrap();
    let mut panel = PackagesPanel::with(std::sync::Arc::new(crate::testing::Fake::default()));
    assert!(panel.open_package_file(path).is_some());
    assert!(
        sent(&mut panel).is_empty(),
        "what the system is is not known yet"
    );
    let mut dnf = crate::testing::daemon(FEDORA);
    dnf.backend = "dnf".into();
    panel.apply(Box::new(Message::Daemon(Ok(dnf))));
    std::fs::remove_file(&file).unwrap();
    assert_eq!(sent(&mut panel), [Request::File(path.into())]);
}
