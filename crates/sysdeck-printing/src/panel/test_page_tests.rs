use sysdeck_ipp::PrinterName;
use tokio::sync::mpsc;

use super::*;
use crate::fixtures::{Fake, id, job, printer};

fn panel_with(fake: &Arc<Fake>) -> PrintingPanel {
    let backend: Arc<dyn PrintBackend> = fake.clone();
    let mut panel = PrintingPanel::new(backend, || 0);
    panel.apply(Box::new(Reply::Printers(fake.printers.clone())));
    panel.apply(Box::new(Reply::Jobs(fake.jobs.lock().unwrap().clone())));
    panel.handle_key(KeyCode::Tab, Focus::Work);
    panel
}

fn fake_with(list: Vec<sysdeck_ipp::Printer>) -> Arc<Fake> {
    Arc::new(Fake {
        printers: Ok(Printers {
            list,
            default: PrinterName::new("hp").ok(),
        }),
        ..Fake::with_jobs(vec![job(1, sysdeck_ipp::JobState::Pending)])
    })
}

fn press(panel: &mut PrintingPanel, key: char) -> Vec<Job> {
    panel.handle_key(KeyCode::Char(key), Focus::Work)
}

#[tokio::test]
async fn t_sends_a_test_page_to_the_chosen_printer_with_its_data_sheet() {
    let fake = fake_with(vec![printer("hp")]);
    let mut panel = panel_with(&fake);
    let (tx, mut rx) = mpsc::channel(4);
    for job in press(&mut panel, 't') {
        job.into_future(tx.clone()).await;
    }
    drop(tx);
    let reply = *rx
        .recv()
        .await
        .unwrap()
        .message
        .downcast::<Reply>()
        .unwrap();
    let Reply::Printed(name, Ok(queued)) = reply else {
        panic!("{reply:?}");
    };
    assert_eq!((name.as_str(), queued), ("hp", id(99)));
    let prints = fake.prints.lock().unwrap();
    assert_eq!(prints.len(), 1);
    let (printer, pdf, job_name) = &prints[0];
    assert_eq!(
        (printer.as_str(), job_name.as_str()),
        ("hp", "sysdeck test page")
    );
    let text = String::from_utf8_lossy(pdf);
    assert!(text.starts_with("%PDF-1.4"), "{text}");
    assert!(
        text.contains("(Default: yes)"),
        "hp is the default of the fake"
    );
}

#[test]
fn a_test_page_is_only_for_printers_that_take_jobs() {
    let mut closed = printer("hp");
    closed.accepting_jobs = false;
    let mut panel = panel_with(&fake_with(vec![closed]));
    assert!(press(&mut panel, 't').is_empty());
    assert_eq!(panel.notice, Some(crate::notice::not_accepting()));
}

#[test]
fn t_does_nothing_on_the_queue_or_without_printers() {
    let mut panel = panel_with(&fake_with(vec![printer("hp")]));
    panel.handle_key(KeyCode::Tab, Focus::Work);
    assert!(press(&mut panel, 't').is_empty(), "the queue has the keys");
    assert!(panel.notice.is_none());
    let mut empty = panel_with(&fake_with(vec![]));
    assert!(press(&mut empty, 't').is_empty());
    assert!(empty.notice.is_none());
}

#[test]
fn the_answer_of_a_test_page_is_told() {
    let mut panel = panel_with(&fake_with(vec![printer("hp")]));
    let hp = PrinterName::new("hp").unwrap();
    panel.apply(Box::new(Reply::Printed(hp.clone(), Ok(id(4)))));
    assert_eq!(panel.notice, Some(crate::notice::printed(&hp, Ok(id(4)))));
}
