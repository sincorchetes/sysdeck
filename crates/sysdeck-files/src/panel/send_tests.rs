//! The dialog for sending files: which files can go, the choice of device and how it ends.

use std::sync::Arc;

use ratatui::{Terminal, backend::TestBackend};

use super::{
    tests::{disk, home, panel_on, press, pump},
    *,
};
use crate::{
    fake::{FakeCourier, MemoryFs, file},
    send::{MAX_FILES, Trouble},
};

pub(super) fn ch(c: char) -> KeyCode {
    KeyCode::Char(c)
}

const PHONE: (&str, &str) = ("Phone", "AA:BB:CC:DD:EE:01");

pub(super) fn with_courier(courier: FakeCourier) -> (FilesPanel, Arc<MemoryFs>, Arc<FakeCourier>) {
    let disk = Arc::new(disk());
    let courier = Arc::new(courier);
    let mut panel = panel_on(&disk, "/home/ana");
    panel.courier = courier.clone();
    (panel, disk, courier)
}

pub(super) fn screen(panel: &mut FilesPanel) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

#[test]
fn only_regular_files_can_be_sent() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[ch('S')]);
    assert!(panel.send.is_none(), "the cursor is on a folder");
    assert_eq!(
        panel.notice.as_deref(),
        Some("Only files can be sent, not folders or links")
    );
    press(&mut panel, &disk, &[KeyCode::Down, KeyCode::Down, ch('S')]);
    assert!(panel.send.is_none(), "a link");
    press(&mut panel, &disk, &[KeyCode::Down, ch('S')]);
    assert!(panel.send.is_some(), "a file");
}

#[test]
fn a_mark_on_a_folder_among_files_stops_it() {
    let (mut panel, disk, _) = with_courier(FakeCourier::with(vec![PHONE]));
    press(&mut panel, &disk, &[ch('*'), ch('S')]);
    assert!(panel.send.is_none(), "docs is a folder");
}

#[test]
fn not_too_many_files_at_once() {
    let many: Vec<_> = (0..=MAX_FILES)
        .map(|n| file(&format!("f{n:02}"), 1))
        .collect();
    let disk = Arc::new(MemoryFs::default().folder("/d", many));
    let mut panel = panel_on(&disk, "/d");
    press(&mut panel, &disk, &[ch('*'), ch('S')]);
    assert!(panel.send.is_none());
    assert!(panel.notice.as_deref().unwrap().contains("Too many"));
}

#[test]
fn the_dialog_takes_every_key_and_the_mouse_is_ignored_under_it() {
    let (mut panel, disk, _) = with_courier(FakeCourier::with(vec![PHONE]));
    press(&mut panel, &disk, &[KeyCode::Down, ch('S')]);
    assert!(panel.captures_text());
    press(&mut panel, &disk, &[ch('x'), ch('d'), ch('D'), ch('a')]);
    assert!(panel.work.confirm.is_none() && panel.typing.is_none());
    let wheel = crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::ScrollDown,
        column: 1,
        row: 1,
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    panel.handle_mouse(wheel);
    assert!(panel.send.is_some());
    press(&mut panel, &disk, &[KeyCode::Esc]);
    assert!(panel.send.is_none() && !panel.captures_text());
}

#[test]
fn the_whole_way_a_file_is_sent_to_a_device_and_the_line_below_says_so() {
    let (mut panel, disk, courier) = with_courier(FakeCourier::with(vec![
        PHONE,
        ("Tablet", "AA:BB:CC:DD:EE:02"),
    ]));
    press(&mut panel, &disk, &[KeyCode::Down, ch('S')]);
    assert!(screen(&mut panel).contains("Send a.txt by:"));
    press(&mut panel, &disk, &[KeyCode::Enter]);
    let text = screen(&mut panel);
    assert!(
        text.contains("Phone  AA:BB:CC:DD:EE:01") && text.contains("Tablet"),
        "{text}"
    );
    press(&mut panel, &disk, &[ch('j'), ch('k'), KeyCode::Enter]);
    assert!(panel.send.is_none());
    assert_eq!(panel.work.info.as_deref(), Some("1 sent to Phone"));
    let sent = courier.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0.name, "Phone");
    assert_eq!(sent[0].1, [std::path::PathBuf::from("/home/ana/a.txt")]);
}

#[test]
fn the_cursor_picks_the_device_and_does_not_go_past_either_end() {
    let (mut panel, disk, courier) = with_courier(FakeCourier::with(vec![
        PHONE,
        ("Tablet", "AA:BB:CC:DD:EE:02"),
    ]));
    press(&mut panel, &disk, &[KeyCode::Down, ch('S'), KeyCode::Enter]);
    press(
        &mut panel,
        &disk,
        &[ch('j'), ch('j'), ch('j'), KeyCode::Enter],
    );
    assert_eq!(courier.sent.lock().unwrap()[0].0.name, "Tablet");
}

#[test]
fn every_marked_file_goes_in_the_order_of_the_list() {
    let (mut panel, disk, courier) = with_courier(FakeCourier::with(vec![PHONE]));
    press(&mut panel, &disk, &[KeyCode::Down, KeyCode::Char(' ')]);
    press(&mut panel, &disk, &[KeyCode::Up, KeyCode::Char(' ')]);
    press(&mut panel, &disk, &[KeyCode::Up]);
    // Only a.txt and b.md are files in /home/ana; docs is a folder and stays unmarked.
    panel.work.marks.clear();
    panel.work.marks.insert("b.md".into());
    panel.work.marks.insert("a.txt".into());
    press(&mut panel, &disk, &[ch('S')]);
    assert!(screen(&mut panel).contains("Send 2 files by:"));
    press(&mut panel, &disk, &[KeyCode::Enter, KeyCode::Enter]);
    let files = courier.sent.lock().unwrap()[0].1.clone();
    assert_eq!(
        files,
        [
            std::path::PathBuf::from("/home/ana/a.txt"),
            "/home/ana/b.md".into()
        ]
    );
}

#[test]
fn no_device_or_no_bluetooth_is_told_inside_the_dialog() {
    let (mut panel, disk, _) = with_courier(FakeCourier::with(vec![]));
    press(&mut panel, &disk, &[KeyCode::Down, ch('S'), KeyCode::Enter]);
    assert!(screen(&mut panel).contains("No paired device takes files"));
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(panel.send.is_some(), "nothing to send to");
    let mut gone = FakeCourier::with(vec![]);
    gone.peers = Err(Trouble::NoBluetooth);
    let (mut panel, disk, _) = with_courier(gone);
    press(&mut panel, &disk, &[KeyCode::Down, ch('S'), KeyCode::Enter]);
    assert!(screen(&mut panel).contains("BlueZ is not running"));
}

#[test]
fn a_sending_that_fails_closes_the_dialog_and_says_why() {
    for (trouble, said) in [
        (Trouble::Refused, "said no"),
        (Trouble::NoAnswer, "Look at its screen"),
        (Trouble::Stalled, "stopped"),
        (Trouble::NoObex, "OBEX service"),
        (Trouble::Cancelled, "Cancelled"),
        (Trouble::Other("link lost".into()), "link lost"),
    ] {
        let mut courier = FakeCourier::with(vec![PHONE]);
        courier.outcome = Some(trouble);
        let (mut panel, disk, _) = with_courier(courier);
        press(
            &mut panel,
            &disk,
            &[KeyCode::Down, ch('S'), KeyCode::Enter, KeyCode::Enter],
        );
        assert!(panel.send.is_none());
        let notice = panel.notice.clone().unwrap();
        assert!(notice.contains(said), "{notice}");
    }
}

#[test]
fn the_progress_is_shown_while_it_goes_and_escape_asks_to_stop() {
    let (mut panel, disk, _) = with_courier(FakeCourier::with(vec![PHONE]));
    press(&mut panel, &disk, &[KeyCode::Down, ch('S'), KeyCode::Enter]);
    // Start without letting the job answer, as it would be while the device decides.
    panel.handle_key(KeyCode::Enter, Focus::Work);
    assert!(screen(&mut panel).contains("Waiting for the device"));
    panel.apply(Box::new(crate::job::Message::Progress(crate::send::Step {
        file: "a.txt".into(),
        number: 1,
        total: 1,
        sent: 50,
        size: 100,
    })));
    let text = screen(&mut panel);
    assert!(
        text.contains("File 1 of 1: a.txt") && text.contains("50 %"),
        "{text}"
    );
    panel.handle_key(KeyCode::Esc, Focus::Work);
    assert!(
        panel.send.is_some(),
        "it closes when the job says it stopped"
    );
    assert!(screen(&mut panel).contains("Cancelling"));
    panel.apply(Box::new(crate::job::Message::Sent(Err(Trouble::Cancelled))));
    assert!(panel.send.is_none());
    assert_eq!(panel.notice.as_deref(), Some("Cancelled"));
    pump(&mut panel, &disk);
}

#[test]
fn an_answer_that_comes_after_the_dialog_was_closed_changes_nothing() {
    let (mut panel, disk, _) = with_courier(FakeCourier::with(vec![PHONE]));
    press(&mut panel, &disk, &[KeyCode::Down, ch('S'), KeyCode::Enter]);
    panel.handle_key(KeyCode::Esc, Focus::Work);
    panel.apply(Box::new(crate::job::Message::Devices(Ok(vec![]))));
    panel.apply(Box::new(crate::job::Message::Sent(Ok(1))));
    assert!(panel.send.is_none() && panel.work.info.is_none());
}
