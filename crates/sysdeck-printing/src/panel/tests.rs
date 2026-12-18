use sysdeck_ipp::JobState::{Completed, Held, Pending};
use tokio::sync::mpsc;

use super::*;
use crate::{
    fixtures::{Fake, job},
    work::Outcome,
};

fn panel_with(fake: &Arc<Fake>) -> PrintingPanel {
    let backend: Arc<dyn PrintBackend> = fake.clone();
    let mut panel = PrintingPanel::new(backend, || 0);
    let reply = |reply: Reply| Box::new(reply) as sysdeck_panel::Message;
    panel.apply(reply(Reply::Printers(fake.printers.clone())));
    panel.apply(reply(Reply::Jobs(fake.jobs.lock().unwrap().clone())));
    panel
}

fn three_jobs() -> Arc<Fake> {
    Arc::new(Fake::with_jobs(vec![
        job(1, Pending),
        job(2, Held),
        job(3, Completed),
    ]))
}

/// Runs the jobs the panel asked for and gives back what they reported.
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

fn press(panel: &mut PrintingPanel, code: KeyCode) -> Vec<Job> {
    panel.handle_key(code, Focus::Work)
}

#[test]
fn the_cursor_moves_inside_the_list_and_stops_at_its_ends() {
    let mut panel = panel_with(&three_jobs());
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Down);
    assert_eq!(panel.job_cursor, 2);
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.job_cursor, 2);
    press(&mut panel, KeyCode::Home);
    assert_eq!(panel.job_cursor, 0);
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.job_cursor, 0);
    press(&mut panel, KeyCode::End);
    assert_eq!(panel.job_cursor, 2);
    press(&mut panel, KeyCode::PageUp);
    assert_eq!(panel.job_cursor, 0);
    press(&mut panel, KeyCode::PageDown);
    assert_eq!(panel.job_cursor, 2);
    press(&mut panel, KeyCode::Char('k'));
    assert_eq!(panel.job_cursor, 1);
}

#[test]
fn tab_gives_the_keys_to_the_other_list_and_back() {
    let mut panel = panel_with(&three_jobs());
    assert_eq!(panel.section, Section::Jobs);
    press(&mut panel, KeyCode::Tab);
    assert_eq!(panel.section, Section::Printers);
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::End);
    assert_eq!((panel.printer_cursor, panel.job_cursor), (0, 0));
    press(&mut panel, KeyCode::Tab);
    assert_eq!(panel.section, Section::Found, "what was found is the third");
    press(&mut panel, KeyCode::Tab);
    assert_eq!(panel.section, Section::Jobs);
}

#[test]
fn the_keys_move_in_what_was_found_and_stay_inside_it() {
    use crate::discovery::samples::{found, usb};
    let mut panel = panel_with(&three_jobs());
    let mut many = found();
    many.usb = vec![usb(), usb()];
    panel.apply(Box::new(Reply::Found(many)));
    assert_eq!(panel.discovered().len(), 3);
    panel.section = Section::Found;
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::PageDown);
    assert_eq!(panel.found_cursor, 2);
    press(&mut panel, KeyCode::Home);
    assert_eq!(panel.found_cursor, 0);
    press(&mut panel, KeyCode::End);
    assert_eq!(panel.found_cursor, 2);
    assert_eq!((panel.printer_cursor, panel.job_cursor), (0, 0));
    panel.apply(Box::new(Reply::Found(found())));
    assert_eq!(
        panel.found_cursor, 1,
        "the cursor stays on a row that is there"
    );
    for key in ['c', 'p', 'u', 't'] {
        assert!(press(&mut panel, KeyCode::Char(key)).is_empty());
    }
    assert!(panel.notice.is_none());
}

#[test]
fn a_panel_with_discovery_starts_three_jobs_and_refreshes_three_and_without_it_two() {
    use crate::discovery::samples::Fixed;
    let fake = three_jobs();
    let mut plain = panel_with(&fake);
    assert_eq!(plain.on_open().len(), 2);
    assert_eq!(press(&mut plain, KeyCode::Char('r')).len(), 2);
    let discovery: Arc<dyn Discovery> = Arc::new(Fixed::new(Default::default()));
    let mut looking = panel_with(&fake).with_discovery(discovery);
    assert_eq!(looking.on_open().len(), 3);
    assert_eq!(press(&mut looking, KeyCode::Char('r')).len(), 3);
}

#[test]
fn the_keys_of_the_sidebar_focus_do_nothing() {
    let mut panel = panel_with(&three_jobs());
    assert!(
        panel
            .handle_key(KeyCode::Char('c'), Focus::Sidebar)
            .is_empty()
    );
    assert!(panel.confirm.is_none());
}

#[test]
fn opening_starts_two_pollers_and_refresh_two_reads() {
    let mut panel = panel_with(&three_jobs());
    assert_eq!(panel.on_open().len(), 2);
    assert_eq!(press(&mut panel, KeyCode::Char('r')).len(), 2);
}

#[tokio::test]
async fn refresh_reads_the_printers_and_the_jobs() {
    let mut panel = panel_with(&three_jobs());
    let asked = replies(press(&mut panel, KeyCode::Char('r'))).await;
    assert!(matches!(asked[0], Reply::Printers(Ok(_))));
    assert!(matches!(asked[1], Reply::Jobs(Ok(_))));
}

#[test]
fn a_cancel_waits_for_y_and_only_y_goes_on() {
    let fake = three_jobs();
    let mut panel = panel_with(&fake);
    assert!(press(&mut panel, KeyCode::Char('c')).is_empty());
    assert!(panel.confirm.is_some());
    assert!(panel.captures_text());
    assert_eq!(press(&mut panel, KeyCode::Char('y')).len(), 1);
    assert!(panel.confirm.is_none());
    assert!(!panel.captures_text());
    assert!(fake.acted().is_empty(), "nothing is sent by the key itself");
}

#[test]
fn any_other_key_withdraws_a_cancel() {
    for code in [
        KeyCode::Char('n'),
        KeyCode::Esc,
        KeyCode::Char('q'),
        KeyCode::Enter,
    ] {
        let mut panel = panel_with(&three_jobs());
        press(&mut panel, KeyCode::Char('c'));
        assert!(press(&mut panel, code).is_empty(), "{code:?}");
        assert!(panel.confirm.is_none(), "{code:?}");
    }
}

#[tokio::test]
async fn the_confirmed_cancel_acts_on_the_job_that_was_chosen() {
    let fake = three_jobs();
    let mut panel = panel_with(&fake);
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('c'));
    let asked = replies(press(&mut panel, KeyCode::Char('y'))).await;
    assert_eq!(fake.acted(), [(Action::Cancel, 2)]);
    assert!(matches!(
        asked[0],
        Reply::Acted(Action::Cancel, Outcome::Done, _)
    ));
}

#[tokio::test]
async fn hold_and_release_act_at_once_on_the_right_states() {
    let fake = three_jobs();
    let mut panel = panel_with(&fake);
    replies(press(&mut panel, KeyCode::Char('p'))).await;
    press(&mut panel, KeyCode::Char('j'));
    replies(press(&mut panel, KeyCode::Char('u'))).await;
    assert_eq!(fake.acted(), [(Action::Hold, 1), (Action::Release, 2)]);
}

#[test]
fn an_action_that_does_not_fit_the_state_is_said_and_not_asked() {
    let mut panel = panel_with(&three_jobs());
    assert!(press(&mut panel, KeyCode::Char('u')).is_empty());
    assert_eq!(panel.notice, Some(crate::notice::not_possible()));
    press(&mut panel, KeyCode::End);
    assert!(press(&mut panel, KeyCode::Char('c')).is_empty());
    assert!(panel.confirm.is_none());
    assert!(press(&mut panel, KeyCode::Char('p')).is_empty());
    assert!(panel.notice.is_some());
    press(&mut panel, KeyCode::Char('k'));
    assert!(
        press(&mut panel, KeyCode::Char('p')).is_empty(),
        "held cannot be held"
    );
}

#[test]
fn job_keys_do_nothing_while_the_printers_have_the_keys() {
    let mut panel = panel_with(&three_jobs());
    press(&mut panel, KeyCode::Tab);
    for key in ['c', 'p', 'u'] {
        assert!(press(&mut panel, KeyCode::Char(key)).is_empty());
    }
    assert!(panel.confirm.is_none() && panel.notice.is_none());
}

#[test]
fn a_new_key_clears_the_last_notice() {
    let mut panel = panel_with(&three_jobs());
    panel.notice = Some(crate::notice::not_possible());
    press(&mut panel, KeyCode::Char('j'));
    assert!(panel.notice.is_none());
}

#[test]
fn the_result_of_an_action_is_told_and_replaces_the_queue() {
    let mut panel = panel_with(&three_jobs());
    panel.job_cursor = 2;
    let after = vec![job(1, Pending)];
    panel.apply(Box::new(Reply::Acted(
        Action::Cancel,
        Outcome::Done,
        Ok(after),
    )));
    assert_eq!(
        panel.notice,
        Some(crate::notice::acted(Action::Cancel, Outcome::Done))
    );
    assert_eq!(panel.job_list().len(), 1);
    assert_eq!(
        panel.job_cursor, 0,
        "the cursor stays inside the shorter list"
    );
}

#[test]
fn a_message_of_another_type_is_ignored() {
    let mut panel = panel_with(&three_jobs());
    panel.apply(Box::new(7_u8));
    assert_eq!(panel.job_list().len(), 3);
}

#[test]
fn not_running_comes_before_any_other_problem() {
    let mut panel = panel_with(&three_jobs());
    assert_eq!(panel.problem(), None);
    panel.printers = Some(Err(Failure::Other));
    assert_eq!(panel.problem(), Some(Failure::Other));
    panel.jobs = Some(Err(Failure::NotRunning));
    assert_eq!(panel.problem(), Some(Failure::NotRunning));
    panel.printers = Some(Err(Failure::NotRunning));
    panel.jobs = Some(Err(Failure::NeedsAuthorization));
    assert_eq!(panel.problem(), Some(Failure::NotRunning));
    panel.printers = None;
    panel.jobs = None;
    assert_eq!(panel.problem(), None);
}

#[test]
fn the_panel_lists_its_shortcuts_and_a_help_line() {
    let panel = panel_with(&three_jobs());
    let groups = panel.shortcuts();
    assert_eq!(groups.len(), 1);
    assert!(!panel.help().is_empty());
}
