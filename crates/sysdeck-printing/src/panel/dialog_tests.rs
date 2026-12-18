use sysdeck_ipp::{Ppd, PpdName, SafeText};
use tokio::sync::mpsc;

use super::*;
use crate::{
    add::Field,
    discovery::{Found, samples},
    fixtures::Fake,
    helper::Driver,
    work::Outcome,
};

fn panel(fake: &Arc<Fake>) -> PrintingPanel {
    let backend: Arc<dyn PrintBackend> = fake.clone();
    let mut panel = PrintingPanel::new(backend, || 0);
    panel.apply(Box::new(Reply::Printers(fake.printers.clone())));
    panel
}

async fn replies(jobs: Vec<Job>) -> Vec<Reply> {
    let (tx, mut rx) = mpsc::channel(8);
    for job in jobs {
        job.into_future(tx.clone()).await;
    }
    drop(tx);
    let mut replies = Vec::new();
    while let Some(update) = rx.recv().await {
        replies.push(*update.message.downcast::<Reply>().unwrap());
    }
    replies
}

async fn settle(panel: &mut PrintingPanel, jobs: Vec<Job>) {
    for reply in replies(jobs).await {
        panel.apply(Box::new(reply));
    }
}

fn key(panel: &mut PrintingPanel, code: KeyCode) -> Vec<Job> {
    panel.handle_key(code, Focus::Work)
}

fn type_text(panel: &mut PrintingPanel, text: &str) {
    text.chars().for_each(|c| {
        key(panel, KeyCode::Char(c));
    });
}

fn ppd(name: &str) -> Ppd {
    Ppd {
        name: PpdName::new(name).unwrap(),
        make: SafeText::new("Acme", 255),
        make_and_model: SafeText::new("Acme Laser", 255),
        language: SafeText::new("en", 255),
        device_id: SafeText::new("", 255),
    }
}

/// Fills the manual form: the host, then the name.
fn filled(panel: &mut PrintingPanel) {
    key(panel, KeyCode::Char('n'));
    key(panel, KeyCode::Tab);
    type_text(panel, "office.lan");
    for _ in 0..5 {
        key(panel, KeyCode::Tab);
    }
    type_text(panel, "office");
}

#[tokio::test(flavor = "multi_thread")]
async fn n_opens_an_empty_form_that_takes_every_key_until_it_closes() {
    let fake = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = panel(&fake);
    assert!(!panel.captures_text());
    assert!(key(&mut panel, KeyCode::Char('n')).is_empty());
    assert!(panel.dialog.is_some() && panel.captures_text());
    key(&mut panel, KeyCode::Char('q'));
    assert!(panel.dialog.is_some(), "q is text, not a way out");
    key(&mut panel, KeyCode::Esc);
    assert!(panel.dialog.is_none() && !panel.captures_text());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_keys_move_choose_and_erase_in_the_form() {
    let fake = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = panel(&fake);
    key(&mut panel, KeyCode::Char('n'));
    let focus = |panel: &PrintingPanel| panel.dialog.as_ref().unwrap().focus;
    let kind = |panel: &PrintingPanel| panel.dialog.as_ref().unwrap().kind;
    key(&mut panel, KeyCode::Down);
    assert_eq!(focus(&panel), Field::Host);
    key(&mut panel, KeyCode::Up);
    assert_eq!(focus(&panel), Field::Connection);
    key(&mut panel, KeyCode::Tab);
    key(&mut panel, KeyCode::BackTab);
    assert_eq!(focus(&panel), Field::Connection);
    key(&mut panel, KeyCode::Right);
    assert_eq!(kind(&panel), crate::connection::Kind::Ipp);
    key(&mut panel, KeyCode::Left);
    assert_eq!(kind(&panel), crate::connection::Kind::Ipps);
    key(&mut panel, KeyCode::Left);
    assert_eq!(kind(&panel), crate::connection::Kind::Lpd);
    key(&mut panel, KeyCode::Tab);
    type_text(&mut panel, "ab");
    key(&mut panel, KeyCode::Backspace);
    assert_eq!(panel.dialog.as_ref().unwrap().host, "a");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_valid_form_asks_once_more_and_only_y_adds() {
    let fake = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = panel(&fake);
    filled(&mut panel);
    assert!(key(&mut panel, KeyCode::Enter).is_empty());
    let staged = panel.dialog.as_ref().unwrap().staged.clone().unwrap();
    assert_eq!(staged.uri.as_str(), "ipps://office.lan:631/ipp/print");
    assert!(fake.adds.lock().unwrap().is_empty(), "nothing yet");
    let jobs = key(&mut panel, KeyCode::Char('y'));
    settle(&mut panel, jobs).await;
    assert_eq!(*fake.adds.lock().unwrap(), [staged]);
    assert!(panel.dialog.is_none());
    assert_eq!(panel.notice.as_ref().unwrap().text, "Printer added");
}

#[tokio::test(flavor = "multi_thread")]
async fn any_other_key_withdraws_the_question_and_keeps_the_form() {
    for code in [KeyCode::Char('n'), KeyCode::Esc, KeyCode::Enter] {
        let fake = Arc::new(Fake::with_jobs(vec![]));
        let mut panel = panel(&fake);
        filled(&mut panel);
        key(&mut panel, KeyCode::Enter);
        assert!(key(&mut panel, code).is_empty());
        let form = panel.dialog.as_ref().expect("the form stays");
        assert!(form.staged.is_none(), "{code:?}");
        assert!(fake.adds.lock().unwrap().is_empty());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_field_is_said_and_nothing_is_asked() {
    let fake = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = panel(&fake);
    key(&mut panel, KeyCode::Char('n'));
    key(&mut panel, KeyCode::Enter);
    let form = panel.dialog.as_ref().unwrap();
    assert!(form.staged.is_none() && form.refused.is_some());
    key(&mut panel, KeyCode::Down);
    type_text(&mut panel, "a@b");
    key(&mut panel, KeyCode::Enter);
    assert!(panel.dialog.as_ref().unwrap().staged.is_none());
    assert!(fake.adds.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_was_taken_meanwhile_is_not_replaced() {
    let fake = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = panel(&fake);
    key(&mut panel, KeyCode::Char('n'));
    key(&mut panel, KeyCode::Tab);
    type_text(&mut panel, "office.lan");
    for _ in 0..5 {
        key(&mut panel, KeyCode::Tab);
    }
    type_text(&mut panel, "hp");
    key(&mut panel, KeyCode::Enter);
    let jobs = key(&mut panel, KeyCode::Char('y'));
    settle(&mut panel, jobs).await;
    assert!(fake.adds.lock().unwrap().is_empty());
    assert!(panel.dialog.is_some(), "the user can choose another name");
    assert!(panel.notice.as_ref().unwrap().text.contains("exists"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_the_helper_keeps_the_form_and_says_why() {
    let mut fake = Fake::with_jobs(vec![]);
    fake.change_result = Err(Failure::NeedsAuthorization);
    let fake = Arc::new(fake);
    let mut panel = panel(&fake);
    filled(&mut panel);
    key(&mut panel, KeyCode::Enter);
    let jobs = key(&mut panel, KeyCode::Char('y'));
    settle(&mut panel, jobs).await;
    assert!(panel.dialog.is_some());
    assert_eq!(
        panel.notice.as_ref().unwrap().text,
        "CUPS says this needs authorization"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_usb_printer_is_chosen_from_the_found_and_its_drivers_are_looked_up_by_device_id() {
    let mut fake = Fake::with_jobs(vec![]);
    fake.ppd_list = Ok(vec![ppd("lsb/hp.ppd")]);
    let fake = Arc::new(fake);
    let mut panel = panel(&fake);
    panel.found = Some(Found {
        usb: vec![samples::usb()],
        network: None,
    });
    panel.section = Section::Found;
    let jobs = key(&mut panel, KeyCode::Char('n'));
    let form = panel.dialog.as_ref().unwrap();
    assert!(form.fixed.is_some());
    settle(&mut panel, jobs).await;
    let asked = fake.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(
        asked[0].device_id.as_deref(),
        Some("MFG:HP;MDL:LaserJet 1020;")
    );
    let form = panel.dialog.as_ref().unwrap();
    assert_eq!(form.drivers.len(), 2);
    assert_eq!(
        form.drivers[form.driver],
        Driver::Installed(PpdName::new("lsb/hp.ppd").unwrap())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_printer_that_cannot_make_a_form_says_so() {
    let fake = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = panel(&fake);
    let mut lpd = samples::network();
    lpd.kind = crate::discovery::ServiceKind::Lpd;
    panel.found = Some(Found {
        usb: vec![],
        network: Some(vec![lpd]),
    });
    panel.section = Section::Found;
    key(&mut panel, KeyCode::Char('n'));
    assert!(panel.dialog.is_none());
    assert_eq!(
        panel.notice.as_ref().unwrap().text,
        "That printer cannot be added from here"
    );
    panel.found = Some(Found::default());
    key(&mut panel, KeyCode::Char('n'));
    assert!(panel.dialog.is_none(), "nothing is chosen");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_search_row_looks_for_the_make_and_a_search_with_no_answer_says_so() {
    let mut fake = Fake::with_jobs(vec![]);
    fake.ppd_list = Ok(vec![]);
    let fake = Arc::new(fake);
    let mut panel = panel(&fake);
    key(&mut panel, KeyCode::Char('n'));
    for _ in 0..4 {
        key(&mut panel, KeyCode::Tab);
    }
    assert!(key(&mut panel, KeyCode::Enter).is_empty(), "no make typed");
    type_text(&mut panel, "Acme");
    let jobs = key(&mut panel, KeyCode::Enter);
    assert_eq!(jobs.len(), 1);
    settle(&mut panel, jobs).await;
    assert_eq!(fake.asked.lock().unwrap()[0].make.as_deref(), Some("Acme"));
    assert!(
        panel
            .notice
            .as_ref()
            .unwrap()
            .text
            .contains("No installed driver")
    );
    assert_eq!(panel.dialog.as_ref().unwrap().drivers.len(), 1);
    panel.apply(Box::new(Reply::Ppds(Err(Failure::NotRunning))));
    assert_eq!(panel.notice.as_ref().unwrap().text, "CUPS is not running");
    panel.dialog = None;
    panel.apply(Box::new(Reply::Ppds(Ok(vec![ppd("a.ppd")]))));
    assert!(
        panel.dialog.is_none(),
        "an answer after the form closed is ignored"
    );
}

#[test]
fn the_form_closes_only_when_the_printer_was_added() {
    let fake = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = panel(&fake);
    for outcome in [
        Outcome::Changed,
        Outcome::Refused(Failure::Other),
        Outcome::Refused(Failure::HelperMissing),
    ] {
        panel.dialog = Some(Form::manual());
        panel.add_ends(outcome);
        assert!(panel.dialog.is_some(), "{outcome:?}");
        assert!(!panel.notice.as_ref().unwrap().good);
    }
    panel.add_ends(Outcome::Done);
    assert!(panel.dialog.is_none());
    assert!(panel.notice.as_ref().unwrap().good);
}

#[test]
fn the_other_keys_of_the_form_are_ignored_when_there_is_no_form() {
    let fake = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = panel(&fake);
    assert!(panel.on_dialog_key(KeyCode::Enter).is_empty());
    assert!(panel.search_drivers().is_empty());
}
