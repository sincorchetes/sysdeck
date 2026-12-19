use sysdeck_core::printing_service::JobRow;
use sysdeck_overlay::{Content, Key};
use tokio::sync::mpsc::unbounded_channel;

use super::*;
use crate::{row::arranged, window::Event};

fn job(id: u32, state: &str, reason: &str, created: u64) -> JobRow {
    (
        id,
        format!("urn:uuid:{id}"),
        "Office".into(),
        format!("job {id}"),
        state.into(),
        reason.into(),
        1,
        created,
        0,
    )
}

fn shown(rows: Vec<JobRow>) -> Vec<(String, Role)> {
    rust_i18n::set_locale("en-US");
    let (acts, _) = unbounded_channel();
    let mut window = Window::new(acts, || 10_000);
    window.event(Event::Jobs(arranged(rows)));
    window.lines().unwrap()
}

fn text(lines: &[(String, Role)]) -> String {
    lines
        .iter()
        .map(|(text, _)| text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_groups_come_with_what_needs_the_user_first_and_their_counts() {
    let lines = shown(vec![
        job(1, "completed", "", 9_000),
        job(2, "pending", "", 9_000),
        job(3, "aborted", "media-empty", 9_000),
        job(4, "processing", "", 9_000),
    ]);
    let all = text(&lines);
    let order: Vec<usize> = ["Failed (1)", "Printing (1)", "Waiting (1)", "Done (1)"]
        .iter()
        .map(|group| {
            all.find(group)
                .unwrap_or_else(|| panic!("{group} in {all}"))
        })
        .collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{all}");
}

#[test]
fn a_failed_job_says_why_in_words_and_its_age() {
    let all = text(&shown(vec![job(3, "aborted", "media-empty", 9_000)]));
    assert!(
        all.contains("Office · job 3 · 16 min ago · out of paper"),
        "{all}"
    );
    let unknown = text(&shown(vec![job(3, "aborted", "some-new-reason", 9_000)]));
    assert!(unknown.contains("some-new-reason"), "{unknown}");
}

#[test]
fn the_chosen_job_is_marked_and_a_failed_one_is_in_the_color_of_trouble() {
    let lines = shown(vec![
        job(1, "aborted", "", 9_000),
        job(2, "aborted", "", 9_000),
    ]);
    let chosen = lines
        .iter()
        .find(|(text, _)| text.starts_with("> "))
        .unwrap();
    assert_eq!(chosen.1, Role::What);
    let other = lines
        .iter()
        .find(|(text, _)| text.contains("job 2"))
        .unwrap();
    assert_eq!(other.1, Role::Wrong);
}

#[test]
fn no_jobs_is_said_and_the_help_is_always_at_the_end() {
    let lines = shown(vec![]);
    assert!(text(&lines).contains("No print jobs"));
    assert_eq!(
        lines.last().unwrap().0,
        "c cancel · h hold · r release · p print again · Esc closes"
    );
}

#[test]
fn only_as_many_lines_as_fit_are_drawn_around_the_chosen_one() {
    rust_i18n::set_locale("en-US");
    let (acts, _) = unbounded_channel();
    let mut window = Window::new(acts, || 10_000);
    window.event(Event::Jobs(arranged(
        (1..=40).map(|n| job(n, "pending", "", 9_000)).collect(),
    )));
    for _ in 0..30 {
        window.key(Key::Down);
    }
    let lines = window.lines().unwrap();
    let all = text(&lines);
    assert!(all.contains("> Office · job 31"), "{all}");
    assert!(lines.len() <= ROWS + 4, "{}", lines.len());
}

#[test]
fn the_missing_service_and_cups_down_are_two_different_messages() {
    rust_i18n::set_locale("en-US");
    let (acts, _) = unbounded_channel();
    let mut window = Window::new(acts, || 0);
    window.event(Event::Missing);
    let missing = text(&window.lines().unwrap());
    window.event(Event::CupsDown);
    let down = text(&window.lines().unwrap());
    assert!(
        missing.contains("printing service of sysdeck is not running"),
        "{missing}"
    );
    assert!(
        down.contains("CUPS is not running or does not answer"),
        "{down}"
    );
}

#[test]
fn what_the_service_answered_is_said_after_the_list() {
    rust_i18n::set_locale("en-US");
    let (acts, _) = unbounded_channel();
    let mut window = Window::new(acts, || 0);
    window.event(Event::Jobs(arranged(vec![job(1, "pending", "", 0)])));
    for (answer, words) in [
        (Answer::Done(crate::row::Action::Cancel), "Job canceled"),
        (Answer::Done(crate::row::Action::Retry), "Job sent again"),
        (
            Answer::Changed,
            "That job changed or is gone; nothing was done",
        ),
        (Answer::Missing, "The printing service is not running"),
        (Answer::Failed, "That could not be done"),
    ] {
        window.event(Event::Answered(answer));
        assert!(text(&window.lines().unwrap()).contains(words), "{words}");
    }
}

#[test]
fn a_time_is_said_in_the_largest_unit_and_not_at_all_when_there_is_none() {
    rust_i18n::set_locale("en-US");
    assert_eq!(age(100, 0), "");
    assert_eq!(age(100, 80), "now");
    assert_eq!(age(1_000, 100), "15 min ago");
    assert_eq!(age(20_000, 100), "5 h ago");
    assert_eq!(age(300_000, 100), "3 d ago");
    assert_eq!(
        age(100, 500),
        "now",
        "a job from the future is not negative"
    );
}

#[test]
fn only_a_failed_job_says_its_reason() {
    let all = text(&shown(vec![
        job(1, "completed", "job-completed-successfully", 9_000),
        job(2, "aborted", "media-jam", 9_000),
    ]));
    assert!(!all.contains("job-completed-successfully"), "{all}");
    assert!(all.contains("paper jam"), "{all}");
}

#[test]
fn the_window_of_lines_follows_the_chosen_job_up_the_list_too() {
    rust_i18n::set_locale("en-US");
    let (acts, _) = unbounded_channel();
    let mut window = Window::new(acts, || 10_000);
    window.event(Event::Jobs(arranged(
        (1..=40).map(|n| job(n, "pending", "", 9_000)).collect(),
    )));
    for _ in 0..14 {
        window.key(Key::Down);
    }
    let all = text(&window.lines().unwrap());
    assert!(all.contains("> Office · job 15"), "{all}");
    assert!(!all.contains("job 40"), "{all}");
}
