//! The table of the timers: what each starts, when it fires next and when it fired last.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_core::units::TimerEntry;
use sysdeck_panel::palette;

use super::{fit, framed, muted};
use crate::panel::ServicesPanel;

pub fn draw(panel: &ServicesPanel, frame: &mut Frame, body: Rect) {
    let block = framed(Some(t!("timers_title").into_owned()));
    let inner = block.inner(body);
    frame.render_widget(block, body);
    let timers: Vec<&TimerEntry> = panel.snapshot.as_ref().map_or(vec![], |s| {
        s.timers
            .iter()
            .filter(|t| panel.scope.takes(t.user))
            .collect()
    });
    if timers.is_empty() {
        frame.render_widget(Paragraph::new(muted(&t!("no_timers"))), inner);
        return;
    }
    let now = now_micros();
    let lines: Vec<Line> = timers.iter().map(|t| timer_row(t, now)).collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

fn timer_row(timer: &TimerEntry, now: u64) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!(" {:<34}", fit(&timer.name, 33)),
            Style::new().fg(palette::text()),
        ),
        Span::styled(
            format!("{:<16}", when(timer.next, now, true)),
            Style::new().fg(palette::accent()),
        ),
        Span::styled(
            format!("{:<16}", when(timer.last, now, false)),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(fit(&timer.activates, 40), Style::new().fg(palette::muted())),
    ])
}

pub(super) fn now_micros() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_micros()).unwrap_or(u64::MAX))
}

/// "in 3h", "2d ago" or a dash, for a moment in microseconds since the epoch.
pub(crate) fn when(moment: Option<u64>, now: u64, future: bool) -> String {
    let Some(moment) = moment else {
        return "-".into();
    };
    let (ahead, span) = if moment >= now {
        (true, moment - now)
    } else {
        (false, now - moment)
    };
    let text = span_text(Duration::from_micros(span));
    match (ahead, future) {
        (true, _) => t!("in_time", time = text).into_owned(),
        (false, _) => t!("ago_time", time = text).into_owned(),
    }
}

/// A span as a person says it, rounded: "40s", "15min", "26h", "3d".
pub(crate) fn span_text(span: Duration) -> String {
    let seconds = span.as_secs_f64();
    match seconds {
        s if s >= 2.0 * 86_400.0 => format!("{}d", (s / 86_400.0).round()),
        s if s >= 3_600.0 => format!("{}h", (s / 3_600.0).round()),
        s if s >= 60.0 => format!("{}min", (s / 60.0).round()),
        s => format!("{}s", s.round()),
    }
}
