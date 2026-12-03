//! What kernel.org said about the releases of Linux, and how it is shown: one line of verdict next
//! to the kernel that runs, and the list of releases.

use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::kernel_org::{Moniker, Release, Verdict, Version, compare};

/// How far the question to kernel.org has got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelState {
    /// The user has not asked: nothing is sent unless they do.
    NotChecked,
    Checking,
    Got(Vec<Release>),
    Failed(String),
}

/// Most releases listed.
const MOST_LISTED: usize = 12;

fn moniker_name(moniker: Moniker) -> String {
    match moniker {
        Moniker::Mainline => t!("moniker_mainline"),
        Moniker::Stable => t!("moniker_stable"),
        Moniker::Longterm => t!("moniker_longterm"),
    }
    .into_owned()
}

/// The verdict as a sentence, and the color that goes with it.
fn verdict_text(verdict: &Verdict) -> (String, Color) {
    match verdict {
        Verdict::Latest(m) => (
            t!("verdict_latest", kind = moniker_name(*m)).into_owned(),
            palette::good(),
        ),
        Verdict::Behind { moniker, latest } => (
            t!(
                "verdict_behind",
                kind = moniker_name(*moniker),
                latest = latest
            )
            .into_owned(),
            palette::warn(),
        ),
        Verdict::Ahead => (t!("verdict_ahead").into_owned(), palette::muted()),
        Verdict::EndOfLife => (t!("verdict_eol").into_owned(), palette::bad()),
        Verdict::Unknown => (t!("verdict_unknown").into_owned(), palette::muted()),
    }
}

/// The line next to the kernel that runs: what kernel.org says of it, or how to ask.
pub fn status_spans(running: &str, state: &KernelState) -> Vec<Span<'static>> {
    let (text, color) = match state {
        KernelState::NotChecked => (t!("kernel_ask").into_owned(), palette::muted()),
        KernelState::Checking => (t!("kernel_checking").into_owned(), palette::muted()),
        KernelState::Failed(reason) => (
            t!("kernel_failed", error = crate::model::clean(reason)).into_owned(),
            palette::bad(),
        ),
        KernelState::Got(releases) => verdict_text(&compare(running, releases)),
    };
    vec![
        Span::styled(
            format!("{:<14}", t!("kernel_status")),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(text, Style::new().fg(color)),
    ]
}

/// The newest first: by date, and by version when the date is the same.
fn newest_first(releases: &[Release]) -> Vec<&Release> {
    let mut sorted: Vec<&Release> = releases.iter().collect();
    sorted.sort_by(|a, b| {
        b.date.cmp(&a.date).then_with(|| {
            let key = |r: &Release| Version::parse(&r.version).map(|v| (v.major, v.minor, v.patch));
            key(b).cmp(&key(a))
        })
    });
    sorted.truncate(MOST_LISTED);
    sorted
}

/// The list of releases, the one of the running kernel marked.
pub fn release_lines(running: &str, state: &KernelState) -> Vec<Line<'static>> {
    let mut lines = vec![Line::styled(
        t!("releases_title").into_owned(),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )];
    let KernelState::Got(releases) = state else {
        lines.push(Line::styled(
            t!("releases_none").into_owned(),
            Style::new().fg(palette::muted()),
        ));
        return lines;
    };
    let mine = Version::parse(running).map(|v| (v.major, v.minor));
    for release in newest_first(releases) {
        let yours = Version::parse(&release.version).map(|v| (v.major, v.minor)) == mine
            && release.moniker != Moniker::Mainline;
        let color = if release.eol {
            palette::bad()
        } else {
            palette::text()
        };
        let mut spans = vec![Span::styled(
            format!(
                " {:<10}{:<14}{:<12}",
                moniker_name(release.moniker),
                release.version,
                release.date
            ),
            Style::new().fg(color),
        )];
        if release.eol {
            spans.push(Span::styled(
                format!("{}  ", t!("eol")),
                Style::new().fg(palette::bad()),
            ));
        }
        if yours {
            spans.push(Span::styled(
                format!("\u{25c0} {}", t!("yours")),
                Style::new().fg(palette::accent()),
            ));
        }
        lines.push(Line::from(spans));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        t!("releases_source").into_owned(),
        Style::new().fg(palette::muted()),
    ));
    lines
}

#[cfg(test)]
mod tests;
