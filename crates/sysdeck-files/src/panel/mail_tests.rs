//! The email way of the dialog for sending.

use std::sync::Arc;

use super::{
    send_tests::{ch, screen, with_courier},
    tests::{press, pump},
    *,
};
use crate::{
    fake::{FakeCourier, MemoryFs},
    send::Trouble,
};

fn mail_form(
    courier: FakeCourier,
    keys: &[KeyCode],
) -> (FilesPanel, Arc<MemoryFs>, Arc<FakeCourier>) {
    let (mut panel, disk, courier) = with_courier(courier);
    press(
        &mut panel,
        &disk,
        &[KeyCode::Down, ch('S'), ch('j'), KeyCode::Enter],
    );
    press(&mut panel, &disk, keys);
    (panel, disk, courier)
}

fn typed(panel: &mut FilesPanel, disk: &MemoryFs, text: &str) {
    for c in text.chars() {
        press(panel, disk, &[ch(c)]);
    }
}

#[test]
fn the_way_can_be_email_and_the_form_starts_with_the_name_of_the_file_as_the_subject() {
    let (mut panel, disk, _) = mail_form(FakeCourier::with(vec![]), &[]);
    let text = screen(&mut panel);
    assert!(
        text.contains("To") && text.contains("Subject") && text.contains("a.txt"),
        "{text}"
    );
    press(&mut panel, &disk, &[KeyCode::Esc]);
    assert!(panel.send.is_none());
}

#[test]
fn the_two_ways_are_shown_and_the_cursor_chooses() {
    let (mut panel, disk, _) = with_courier(FakeCourier::with(vec![]));
    press(&mut panel, &disk, &[KeyCode::Down, ch('S')]);
    let text = screen(&mut panel);
    assert!(
        text.contains("Bluetooth") && text.contains("Email"),
        "{text}"
    );
}

#[test]
fn the_message_goes_to_the_mail_client_with_the_files_and_the_line_below_says_so() {
    let (mut panel, disk, courier) = mail_form(FakeCourier::with(vec![]), &[]);
    typed(&mut panel, &disk, "ana@example.com, bob@example.org");
    press(&mut panel, &disk, &[KeyCode::Tab]);
    typed(&mut panel, &disk, " here");
    press(&mut panel, &disk, &[KeyCode::Tab]);
    typed(&mut panel, &disk, "hello");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(panel.send.is_none());
    assert!(
        panel
            .work
            .info
            .as_deref()
            .unwrap()
            .contains("mail client was opened")
    );
    let mails = courier.mails.lock().unwrap().clone();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].0.addresses, ["ana@example.com", "bob@example.org"]);
    assert_eq!(mails[0].0.subject, "a.txt here");
    assert_eq!(mails[0].0.body, "hello");
    assert_eq!(mails[0].1, [std::path::PathBuf::from("/home/ana/a.txt")]);
}

#[test]
fn the_keys_that_close_other_boxes_are_text_in_the_form() {
    let (mut panel, disk, _) = mail_form(FakeCourier::with(vec![]), &[]);
    typed(&mut panel, &disk, "qq");
    assert!(panel.send.is_some());
}

#[test]
fn a_bad_address_keeps_the_form_open_and_says_what_to_write() {
    let (mut panel, disk, courier) = mail_form(FakeCourier::with(vec![]), &[]);
    typed(&mut panel, &disk, "not an address");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(panel.send.is_some());
    assert!(screen(&mut panel).contains("name@example.com"));
    assert!(courier.mails.lock().unwrap().is_empty());
}

#[test]
fn nobody_yet_is_fine_and_several_files_give_a_subject_with_the_count() {
    let (mut panel, disk, courier) = with_courier(FakeCourier::with(vec![]));
    panel.work.marks.insert("a.txt".into());
    panel.work.marks.insert("b.md".into());
    press(
        &mut panel,
        &disk,
        &[ch('S'), ch('j'), KeyCode::Enter, KeyCode::Enter],
    );
    let mails = courier.mails.lock().unwrap().clone();
    assert_eq!(mails[0].0.addresses.len(), 0);
    assert_eq!(mails[0].0.subject, "2 files");
}

#[test]
fn a_portal_that_is_not_there_or_a_missing_mail_client_is_told() {
    for (trouble, said) in [
        (Trouble::NoPortal, "graphical session"),
        (Trouble::NoMailClient, "mail client"),
        (Trouble::Cancelled, "Cancelled"),
    ] {
        let mut courier = FakeCourier::with(vec![]);
        courier.outcome = Some(trouble);
        let (mut panel, disk, _) = mail_form(courier, &[KeyCode::Enter]);
        press(&mut panel, &disk, &[]);
        assert!(panel.send.is_none());
        let notice = panel.notice.clone().unwrap();
        assert!(notice.contains(said), "{notice}");
    }
}

#[test]
fn an_answer_of_the_portal_that_comes_late_changes_nothing() {
    let (mut panel, disk, _) = mail_form(FakeCourier::with(vec![]), &[KeyCode::Esc]);
    panel.apply(Box::new(crate::job::Message::Emailed(Ok(()))));
    assert!(panel.work.info.is_none());
    pump(&mut panel, &disk);
}
