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
fn the_form_has_the_usual_fields_the_files_are_named_in_its_title_and_the_subject_is_empty() {
    let (mut panel, disk, _) = mail_form(FakeCourier::with(vec![]), &[]);
    let text = screen(&mut panel);
    for field in ["To", "Cc", "Bcc", "Subject", "Message"] {
        assert!(text.contains(field), "{field}: {text}");
    }
    assert!(text.contains("attaching a.txt"), "{text}");
    assert!(text.contains("Enter: open the mail client"), "{text}");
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
    typed(&mut panel, &disk, "carol@example.com");
    press(&mut panel, &disk, &[KeyCode::Tab]);
    typed(&mut panel, &disk, "dave@example.com");
    press(&mut panel, &disk, &[KeyCode::Tab]);
    typed(&mut panel, &disk, "Pictures");
    press(&mut panel, &disk, &[KeyCode::Tab]);
    typed(&mut panel, &disk, "hello");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(panel.send.is_none());
    let info = panel.work.info.as_deref().unwrap();
    assert!(info.contains("mail client was opened"), "{info}");
    let mails = courier.mails.lock().unwrap().clone();
    assert_eq!(mails.len(), 1);
    let mail = &mails[0].0;
    assert_eq!(mail.to, ["ana@example.com", "bob@example.org"]);
    assert_eq!(
        (mail.cc.as_slice(), mail.bcc.as_slice()),
        (
            &["carol@example.com".to_owned()][..],
            &["dave@example.com".to_owned()][..]
        )
    );
    assert_eq!(
        (mail.subject.as_str(), mail.body.as_str()),
        ("Pictures", "hello")
    );
    assert_eq!(mails[0].1, [std::path::PathBuf::from("/home/ana/a.txt")]);
}

#[test]
fn the_keys_that_close_other_boxes_are_text_in_the_form() {
    let (mut panel, disk, _) = mail_form(FakeCourier::with(vec![]), &[]);
    typed(&mut panel, &disk, "qq");
    assert!(panel.send.is_some());
}

#[test]
fn a_bad_address_in_any_of_the_three_lists_keeps_the_form_open_and_says_what_to_write() {
    for tabs in 0..3 {
        let (mut panel, disk, courier) = mail_form(FakeCourier::with(vec![]), &[]);
        press(&mut panel, &disk, &vec![KeyCode::Tab; tabs]);
        typed(&mut panel, &disk, "not an address");
        press(&mut panel, &disk, &[KeyCode::Enter]);
        assert!(panel.send.is_some(), "list {tabs}");
        assert!(screen(&mut panel).contains("name@example.com"));
        assert!(courier.mails.lock().unwrap().is_empty());
    }
}

#[test]
fn nobody_yet_is_fine_and_several_files_are_counted_in_the_title_not_in_the_subject() {
    let (mut panel, disk, courier) = with_courier(FakeCourier::with(vec![]));
    panel.work.marks.insert("a.txt".into());
    panel.work.marks.insert("b.md".into());
    press(&mut panel, &disk, &[ch('S'), ch('j'), KeyCode::Enter]);
    assert!(screen(&mut panel).contains("attaching 2 files"));
    press(&mut panel, &disk, &[KeyCode::Enter]);
    let mails = courier.mails.lock().unwrap().clone();
    assert!(mails[0].0.to.is_empty() && mails[0].0.cc.is_empty() && mails[0].0.bcc.is_empty());
    assert_eq!(mails[0].0.subject, "");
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
