//! Installing a package file.

use crossterm::event::KeyCode;
use sysdeck_packagekit::{Details, Exit, Finished};
use sysdeck_panel::PanelView;
use sysdeck_testutil::TempDir;

use super::*;
use crate::{
    act::{Act, PackageFile},
    file::{Pin, Trust},
    testing::{press, ready, sent},
};

/// The system temporary folder is shared by design: only what is below it is examined.
fn trusting() -> Trust {
    Trust::through(&std::env::temp_dir())
}

/// A package file of the user in a folder of its own, and the pin of it.
fn made(dir: &TempDir, name: &str) -> (String, Pin) {
    let file = dir.path().join(name);
    std::fs::write(&file, "x").unwrap();
    (
        file.to_str().unwrap().to_owned(),
        Pin::take(&file, &trusting()).unwrap(),
    )
}

fn finished(exit: Exit) -> Message {
    Message::Done(Ok(Finished { exit, error: None }))
}

/// A panel that has installed, with only trusted packages, a file that nothing signs.
fn refused_as_unsigned(dir: &TempDir) -> PackagesPanel {
    let (path, pin) = made(dir, "a.deb");
    let mut panel = ready(FEDORA);
    panel.file_pin = Some(pin);
    panel.stage = Stage::ReadingFile(path.clone());
    panel.apply(Box::new(Message::File {
        path,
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
    let dir = TempDir::new("pkg");
    for wrong in ["n", ""] {
        let mut panel = refused_as_unsigned(&dir);
        typed(&mut panel, wrong);
        press(&mut panel, KeyCode::Enter);
        assert!(
            sent(&mut panel).is_empty() && panel.stage == Stage::Idle,
            "{wrong}"
        );
    }
    let mut panel = refused_as_unsigned(&dir);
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
fn the_question_says_that_the_check_narrows_the_window_and_does_not_close_it() {
    let dir = TempDir::new("pkg");
    let (path, pin) = made(&dir, "a.deb");
    let file = PackageFile::new(path.clone(), None, &Details::default(), pin);
    let lines = Act::File(file).details();
    assert_eq!(lines[0], path);
    assert!(lines[1].contains("MiB"), "{lines:?}");
    assert!(lines[2].contains("narrows but does not close"), "{lines:?}");
}

#[test]
fn the_path_is_typed_corrected_bounded_and_given_up() {
    let mut panel = ready(FEDORA);
    press(&mut panel, KeyCode::Char('f'));
    typed(&mut panel, "ab\u{7}c");
    press(&mut panel, KeyCode::Backspace);
    assert_eq!(panel.file_box.as_ref().unwrap().typed, "ab");
    for _ in 0..2000 {
        press(&mut panel, KeyCode::Char('x'));
    }
    assert_eq!(panel.file_box.as_ref().unwrap().typed.len(), 1024);
    press(&mut panel, KeyCode::Esc);
    assert!(panel.file_box.is_none());
}

#[test]
fn only_a_single_letter_is_typed_to_pass_over_a_missing_signature() {
    let dir = TempDir::new("pkg");
    let mut panel = refused_as_unsigned(&dir);
    typed(&mut panel, "yn");
    assert!(matches!(&panel.stage, Stage::Untrusted(_, word) if word == "y"));
    press(&mut panel, KeyCode::Backspace);
    assert!(matches!(&panel.stage, Stage::Untrusted(_, word) if word.is_empty()));
}

#[test]
fn a_file_handed_over_while_something_is_being_done_waits_for_nothing_and_says_so() {
    let dir = TempDir::new("pkg");
    let (path, _) = made(&dir, "a.deb");
    let mut panel = ready(FEDORA);
    panel.stage = Stage::Working;
    assert!(panel.open_package_file(&path).is_some());
    assert!(sent(&mut panel).is_empty());
    assert_eq!(panel.notice.as_ref().map(|n| n.1), Some(false));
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

    // A file of the user that nobody else can write, under a name pacman would take.
    let dir = TempDir::new("pkg");
    let file = dir.path().join("a-1:x.pkg.tar.zst");
    std::fs::write(&file, "x").unwrap();
    panel.trust = trusting();
    panel.file_box.as_mut().unwrap().typed = file.to_str().unwrap().into();
    press(&mut panel, KeyCode::Enter);
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(
        panel.take_command(),
        Some(format!("sudo pacman -U {}", file.display()))
    );
    assert!(sent(&mut panel).is_empty(), "PackageKit is asked nothing");
}

#[test]
fn a_file_handed_over_waits_for_packagekit_and_then_is_read() {
    let dir = TempDir::new("pkg");
    let file = dir.path().join("hand.rpm");
    std::fs::write(&file, "x").unwrap();
    let path = file.to_str().unwrap();
    let mut panel = PackagesPanel::with(std::sync::Arc::new(crate::testing::Fake::default()));
    panel.trust = trusting();
    assert!(panel.open_package_file(path).is_some());
    assert!(
        sent(&mut panel).is_empty(),
        "what the system is is not known yet"
    );
    let mut dnf = crate::testing::daemon(FEDORA);
    dnf.backend = "dnf".into();
    panel.apply(Box::new(Message::Daemon(Ok(dnf))));
    assert_eq!(sent(&mut panel), [Request::File(path.into())]);
    assert!(
        panel.file_pin.is_some(),
        "the file is pinned as it was typed"
    );
}
