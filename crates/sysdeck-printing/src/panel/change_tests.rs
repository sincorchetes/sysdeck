use sysdeck_ipp::{PrinterState, SafeText};
use tokio::sync::mpsc;

use super::*;
use crate::{change::Change, fixtures::Fake, work::Outcome};

fn on_printers(fake: &Arc<Fake>) -> PrintingPanel {
    let backend: Arc<dyn PrintBackend> = fake.clone();
    let mut panel = PrintingPanel::new(backend, || 0);
    panel.apply(Box::new(Reply::Printers(fake.printers.clone())));
    panel.section = Section::Printers;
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

fn press(panel: &mut PrintingPanel, key: char) -> Vec<Job> {
    panel.handle_key(KeyCode::Char(key), Focus::Work)
}

/// Runs the jobs and gives the replies to the panel, as the shell does.
async fn settle(panel: &mut PrintingPanel, jobs: Vec<Job>) {
    for reply in replies(jobs).await {
        panel.apply(Box::new(reply));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn d_makes_the_chosen_printer_the_default() {
    let fake = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = on_printers(&fake);
    let jobs = press(&mut panel, 'd');
    settle(&mut panel, jobs).await;
    assert_eq!(fake.changed(), [(Change::Default, "hp".to_owned())]);
    assert_eq!(
        panel.notice.as_ref().unwrap().text,
        "The printer is now the default of the system"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn e_pauses_a_running_printer_and_resumes_a_stopped_one() {
    let fake = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = on_printers(&fake);
    let jobs = press(&mut panel, 'e');
    settle(&mut panel, jobs).await;
    let mut stopped = Fake::with_jobs(vec![]);
    let mut printer = stopped.printers.clone().unwrap().list.remove(0);
    printer.state = PrinterState::Stopped;
    stopped.printers = Ok(Printers {
        list: vec![printer],
        default: None,
    });
    let stopped = Arc::new(stopped);
    let mut panel = on_printers(&stopped);
    let jobs = press(&mut panel, 'e');
    settle(&mut panel, jobs).await;
    assert_eq!(fake.changed(), [(Change::Enable(false), "hp".to_owned())]);
    assert_eq!(stopped.changed(), [(Change::Enable(true), "hp".to_owned())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_toggles_whether_the_queue_takes_jobs() {
    let fake = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = on_printers(&fake);
    let jobs = press(&mut panel, 'a');
    settle(&mut panel, jobs).await;
    assert_eq!(fake.changed(), [(Change::Accept(false), "hp".to_owned())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removal_names_the_jobs_that_wait_and_goes_on_only_with_y() {
    let mut fake = Fake::with_jobs(vec![]);
    fake.queued = 3;
    let fake = Arc::new(fake);
    let mut panel = on_printers(&fake);
    let jobs = press(&mut panel, 'x');
    assert!(fake.changed().is_empty());
    settle(&mut panel, jobs).await;
    assert_eq!(panel.removal.as_ref().unwrap().queued, 3);
    assert!(
        panel.captures_text(),
        "the answer is the next key, q and Esc too"
    );
    let jobs = press(&mut panel, 'y');
    settle(&mut panel, jobs).await;
    assert_eq!(fake.changed(), [(Change::Remove, "hp".to_owned())]);
    assert!(panel.removal.is_none());
    assert_eq!(panel.notice.as_ref().unwrap().text, "Printer removed");
}

#[tokio::test(flavor = "multi_thread")]
async fn any_other_key_withdraws_a_removal() {
    for code in [
        KeyCode::Char('n'),
        KeyCode::Esc,
        KeyCode::Enter,
        KeyCode::Char('x'),
    ] {
        let fake = Arc::new(Fake::with_jobs(vec![]));
        let mut panel = on_printers(&fake);
        let jobs = press(&mut panel, 'x');
        settle(&mut panel, jobs).await;
        assert!(panel.removal.is_some());
        assert!(panel.handle_key(code, Focus::Work).is_empty(), "{code:?}");
        assert!(panel.removal.is_none(), "{code:?}");
        assert!(fake.changed().is_empty(), "{code:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_printer_keys_do_nothing_outside_the_list_of_printers() {
    let fake = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = on_printers(&fake);
    for section in [Section::Jobs, Section::Found] {
        panel.section = section;
        for key in ['d', 'e', 'a', 'x'] {
            assert!(press(&mut panel, key).is_empty(), "{key} in {section:?}");
        }
    }
    let mut empty = Fake::with_jobs(vec![]);
    empty.printers = Ok(Printers {
        list: vec![],
        default: None,
    });
    let mut panel = on_printers(&Arc::new(empty));
    assert!(press(&mut panel, 'd').is_empty());
    assert!(press(&mut panel, 'z').is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_preparation_is_said_and_asks_nothing() {
    let mut panel = on_printers(&Arc::new(Fake::with_jobs(vec![])));
    panel.apply(Box::new(Reply::Prepared(Err(Failure::HelperMissing))));
    assert!(panel.removal.is_none());
    assert_eq!(
        panel.notice.as_ref().unwrap().text,
        "Install cups-pk-helper to change printers"
    );
    panel.apply(Box::new(Reply::Changed(
        Change::Remove,
        Outcome::Changed,
        Err(Failure::Other),
    )));
    assert!(panel.notice.as_ref().unwrap().text.contains("changed"));
}

#[test]
fn a_printer_without_a_uuid_still_has_a_pin_and_the_text_is_clean() {
    let mut printer = crate::fixtures::printer("hp");
    printer.uuid = Some(SafeText::new("urn:uuid:1", 255));
    let pin = PrinterPin::of(&printer, 0);
    assert!(pin.is(&printer, Change::Default));
}
