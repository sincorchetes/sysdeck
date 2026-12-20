//! The two lines under the rows: a restore that goes or how the last one ended, and what the lists
//! left out.

use ratatui::{style::Style, text::Line};
use rust_i18n::t;
use sysdeck_panel::{Load, palette};

use crate::{
    draw::{hint, muted},
    panel::BackupsPanel,
    state::Outcome,
    text::{bytes, clean, failure},
};

pub fn lines(panel: &BackupsPanel) -> Vec<Line<'static>> {
    let browser = &panel.browser;
    let first = if let Some(hint @ Outcome::Hint(_)) = &browser.outcome {
        outcome_line(hint)
    } else if let Some(running) = &browser.running {
        let seconds = panel.since.map_or(0, |since| since.elapsed().as_secs());
        let key = if running.cancelling {
            "stopping"
        } else {
            "running"
        };
        let words = t!(
            key,
            name = clean(&running.pin.name, 60),
            seconds = seconds,
            files = running.files,
            bytes = bytes(running.bytes)
        );
        Line::styled(format!(" {words}"), Style::new().fg(palette::warn()))
    } else if let Some(done) = &browser.outcome {
        outcome_line(done)
    } else {
        Line::raw("")
    };
    vec![first, left_out(panel)]
}

pub fn outcome_line(outcome: &Outcome) -> Line<'static> {
    match outcome {
        Outcome::Done { name, delivered } => Line::styled(
            format!(
                " {}",
                t!(
                    "done",
                    name = clean(name, 60),
                    files = delivered.files,
                    folders = delivered.folders,
                    bytes = bytes(delivered.bytes),
                    folder = clean(&delivered.folder, 200)
                )
            ),
            Style::new().fg(palette::good()),
        ),
        Outcome::Failed(why) => Line::styled(
            format!(" {}", failure(*why)),
            Style::new().fg(palette::bad()),
        ),
        Outcome::Hint(why) => {
            Line::styled(format!(" {}", hint(*why)), Style::new().fg(palette::warn()))
        }
        Outcome::Stopped { name } => {
            let words = t!("stopped", name = clean(name, 60));
            Line::styled(format!(" {words}"), Style::new().fg(palette::good()))
        }
        Outcome::StopNotConfirmed { name } => {
            let words = t!("stop_not_confirmed", name = clean(name, 60));
            Line::styled(format!(" {words}"), Style::new().fg(palette::bad()))
        }
        Outcome::Lost { name } => {
            let words = t!("lost", name = clean(name, 60));
            Line::styled(format!(" {words}"), Style::new().fg(palette::warn()))
        }
    }
}

/// What the list on screen does not hold, and what a finished restore left out or made safer.
fn left_out(panel: &BackupsPanel) -> Line<'static> {
    let browser = &panel.browser;
    if let Some(Outcome::Done { delivered, .. }) = &browser.outcome {
        if delivered.adjusted > 0 {
            return muted(&t!("done_adjusted", n = delivered.adjusted));
        }
        return Line::raw("");
    }
    let (truncated, hidden, most) = match (&browser.place, &browser.snapshots) {
        (Some(place), _) => match &place.tree {
            Load::Ready(list) => (list.truncated, list.hidden, list.rows.len()),
            _ => return Line::raw(""),
        },
        (None, Load::Ready(list)) => (list.truncated, 0, list.rows.len()),
        _ => return Line::raw(""),
    };
    if truncated {
        let key = if browser.place.is_some() {
            "truncated_folder"
        } else {
            "truncated_snapshots"
        };
        return muted(&t!(key, n = most));
    }
    if hidden > 0 {
        return muted(&t!("hidden_entries", n = hidden));
    }
    Line::raw("")
}
