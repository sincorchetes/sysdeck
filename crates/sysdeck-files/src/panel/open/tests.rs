use std::path::Path;

use crossterm::event::KeyCode;
use sysdeck_panel::PanelView;

use super::editor_command;
use crate::{
    fake::FakeCourier,
    panel::{
        send_tests::{ch, with_courier},
        tests::press,
    },
    send::Trouble,
};

/// In the home folder of the test disk the cursor starts on `docs`; the next one is `a.txt`.
const ON_A_FILE: [KeyCode; 1] = [KeyCode::Down];

#[test]
fn a_file_is_opened_with_the_portal_and_the_line_says_so() {
    let (mut panel, disk, courier) = with_courier(FakeCourier::with(vec![]));
    press(&mut panel, &*disk, &ON_A_FILE);
    press(&mut panel, &*disk, &[ch('o')]);
    assert_eq!(
        *courier.opened.lock().unwrap(),
        [("/home/ana/a.txt".into(), false)]
    );
    assert_eq!(panel.work.info.as_deref(), Some("Opened"));
    assert!(panel.take_command().is_none());
}

#[test]
fn a_capital_o_asks_which_program() {
    let (mut panel, disk, courier) = with_courier(FakeCourier::with(vec![]));
    press(&mut panel, &*disk, &ON_A_FILE);
    press(&mut panel, &*disk, &[ch('O')]);
    assert!(courier.opened.lock().unwrap()[0].1);
}

#[test]
fn enter_on_a_file_opens_it_and_on_a_folder_goes_in() {
    let (mut panel, disk, courier) = with_courier(FakeCourier::with(vec![]));
    press(&mut panel, &*disk, &[KeyCode::Enter]);
    assert!(courier.opened.lock().unwrap().is_empty());
    assert!(panel.folder.ends_with("docs"));
    press(&mut panel, &*disk, &[ch('-')]);
    press(&mut panel, &*disk, &ON_A_FILE);
    press(&mut panel, &*disk, &[KeyCode::Enter]);
    assert_eq!(courier.opened.lock().unwrap().len(), 1);
}

#[test]
fn a_folder_is_not_opened_with_o() {
    let (mut panel, disk, courier) = with_courier(FakeCourier::with(vec![]));
    press(&mut panel, &*disk, &[ch('o')]);
    assert!(courier.opened.lock().unwrap().is_empty());
    assert_eq!(
        panel.notice.as_deref(),
        Some("Only files can be opened, not folders, links or what a name hides")
    );
}

#[test]
fn without_a_desktop_a_text_file_goes_to_the_terminal_with_the_editor_and_nothing_runs() {
    let mut courier = FakeCourier::with(vec![]);
    courier.outcome = Some(Trouble::NoPortal);
    let (mut panel, disk, _) = with_courier(courier);
    panel.opening.editor = Some("nvim".into());
    press(&mut panel, &*disk, &ON_A_FILE);
    press(&mut panel, &*disk, &[ch('o')]);
    assert_eq!(
        panel.take_command().as_deref(),
        Some("nvim '/home/ana/a.txt'")
    );
    assert!(panel.notice.as_deref().unwrap().contains("press Enter"));
    assert!(panel.take_command().is_none(), "read once");
}

#[test]
fn without_a_desktop_or_an_editor_it_says_what_to_set() {
    let mut courier = FakeCourier::with(vec![]);
    courier.outcome = Some(Trouble::NoPortal);
    let (mut panel, disk, _) = with_courier(courier);
    panel.opening.editor = None;
    press(&mut panel, &*disk, &ON_A_FILE);
    press(&mut panel, &*disk, &[ch('o')]);
    assert!(panel.take_command().is_none());
    assert!(panel.notice.as_deref().unwrap().contains("VISUAL"));
}

#[test]
fn without_a_desktop_what_is_not_text_is_not_opened() {
    let disk = std::sync::Arc::new(
        crate::panel::tests::disk().shown("/home/ana/b.md", crate::model::Preview::Binary(5)),
    );
    let mut panel = crate::panel::tests::panel_on(&disk, "/home/ana");
    let mut courier = FakeCourier::with(vec![]);
    courier.outcome = Some(Trouble::NoPortal);
    panel.courier = std::sync::Arc::new(courier);
    panel.opening.editor = Some("nvim".into());
    press(&mut panel, &*disk, &[KeyCode::Down, KeyCode::Down, ch('o')]);
    assert!(panel.take_command().is_none());
    assert!(panel.notice.as_deref().unwrap().contains("only text files"));
}

#[test]
fn another_trouble_is_told_and_nothing_goes_to_the_terminal() {
    let mut courier = FakeCourier::with(vec![]);
    courier.outcome = Some(Trouble::Cancelled);
    let (mut panel, disk, _) = with_courier(courier);
    panel.opening.editor = Some("nvim".into());
    press(&mut panel, &*disk, &ON_A_FILE);
    press(&mut panel, &*disk, &[ch('o')]);
    assert!(panel.take_command().is_none());
    assert_eq!(panel.notice.as_deref(), Some("Cancelled"));
}

#[test]
fn the_path_is_quoted_and_a_control_character_stops_the_line() {
    assert_eq!(
        editor_command("vi", Path::new("/a b/it's.txt")).as_deref(),
        Some(r"vi '/a b/it'\''s.txt'")
    );
    assert_eq!(editor_command("vi", Path::new("/a\nb")), None);
    assert_eq!(
        editor_command("vi\n", Path::new("/a")).as_deref(),
        Some("vi '/a'")
    );
    assert_eq!(editor_command("vi\x1b", Path::new("/a")), None);
    assert_eq!(editor_command("  ", Path::new("/a")), None);
}
