use super::*;
use crate::kernel_org::Moniker;

fn release(moniker: Moniker, version: &str, date: &str, eol: bool) -> Release {
    Release {
        moniker,
        version: version.into(),
        date: date.into(),
        eol,
    }
}

fn got() -> KernelState {
    KernelState::Got(vec![
        release(Moniker::Mainline, "7.4-rc5", "2026-11-29", false),
        release(Moniker::Longterm, "6.18.66", "2026-11-30", false),
        release(Moniker::Stable, "7.3.7", "2026-11-30", false),
        release(Moniker::Stable, "7.2.12", "2026-10-20", true),
    ])
}

fn text(spans: &[Span<'_>]) -> String {
    spans.iter().map(|s| s.content.to_string()).collect()
}

fn lines(lines: &[Line<'_>]) -> String {
    lines
        .iter()
        .map(|l| text(&l.spans))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn before_the_question_it_says_how_to_ask_and_nothing_has_been_sent() {
    assert!(text(&status_spans("6.18.63", &KernelState::NotChecked)).contains("c: ask kernel.org"));
    assert!(text(&status_spans("6.18.63", &KernelState::Checking)).contains("Asking"));
    let failed = status_spans("6.18.63", &KernelState::Failed("no route\u{1b}".into()));
    let shown = text(&failed);
    assert!(shown.contains("no route") && !shown.contains('\u{1b}'));
}

#[test]
fn the_verdict_for_the_running_kernel_is_told() {
    let say = |running: &str| text(&status_spans(running, &got()));
    assert!(say("6.18.66").contains("up to date") && say("6.18.66").contains("LTS"));
    assert!(say("6.18.63").contains("6.18.66 is out"));
    assert!(say("7.2.12").contains("no longer maintained"));
    assert!(say("7.4.0-rc5").contains("newer than"));
    assert!(say("custom").contains("could not be compared"));
}

#[test]
fn the_list_is_newest_first_marks_the_end_of_life_and_the_series_that_runs() {
    let shown = lines(&release_lines("6.18.63", &got()));
    let at = |needle: &str| {
        shown
            .find(needle)
            .unwrap_or_else(|| panic!("{needle}\n{shown}"))
    };
    assert!(at("7.3.7") < at("7.2.12"), "by date");
    assert!(at("6.18.66") < at("7.2.12"));
    assert!(shown.contains("end of life"));
    let yours: Vec<_> = shown.lines().filter(|l| l.contains("yours")).collect();
    assert_eq!(yours.len(), 1, "{shown}");
    assert!(yours[0].contains("6.18.66"));
}

#[test]
fn before_the_question_the_list_says_how_to_ask() {
    assert!(lines(&release_lines("6.18.63", &KernelState::NotChecked)).contains("Not asked yet"));
}

#[test]
fn the_list_is_bounded() {
    let many = KernelState::Got(
        (0..40)
            .map(|n| release(Moniker::Stable, &format!("6.{n}.1"), "2026-01-01", false))
            .collect(),
    );
    // A title, the most listed, a blank line and the source.
    assert_eq!(release_lines("6.1.1", &many).len(), 1 + MOST_LISTED + 2);
}
