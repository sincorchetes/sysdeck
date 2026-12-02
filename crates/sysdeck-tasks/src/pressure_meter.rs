//! The line of the meters about pressure: how much of the last ten seconds work was stuck
//! waiting for the CPU, for memory or for the disk. A machine can be "slow" with the CPU
//! idle; this says why.

use ratatui::{
    style::{Color, Style},
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_core::host::{Pressure, pressure::Stall};
use sysdeck_panel::palette;

/// From this much of the time stalled the pressure is worth a look.
const NOTICEABLE: f64 = 10.0;
/// From this much it is hurting.
const HEAVY: f64 = 40.0;

/// The line, or none when the kernel keeps no pressure at all.
pub fn line(pressure: &Pressure) -> Option<Line<'static>> {
    let resources = [
        (t!("pressure.cpu"), pressure.cpu),
        (t!("pressure.memory"), pressure.memory),
        (t!("pressure.io"), pressure.io),
    ];
    let muted = Style::new().fg(palette::muted());
    let mut spans = vec![Span::styled(t!("pressure.title").into_owned(), muted)];
    let mut any = false;
    for (name, stall) in resources {
        let Some(stall) = stall else { continue };
        any = true;
        spans.push(Span::raw("  "));
        spans.push(Span::styled(
            format!("{name} {}", words(&stall)),
            Style::new().fg(color(stall.some.ten_seconds)),
        ));
    }
    any.then(|| {
        spans.push(Span::styled(format!("   {}", t!("pressure.hint")), muted));
        Line::from(spans)
    })
}

/// `2.4%`, and the share in which every task was stalled in parentheses when there is one.
fn words(stall: &Stall) -> String {
    match stall.full {
        Some(full) => format!("{:.1}% ({:.1}%)", stall.some.ten_seconds, full.ten_seconds),
        None => format!("{:.1}%", stall.some.ten_seconds),
    }
}

pub(crate) fn color(percent: f64) -> Color {
    match percent {
        p if p < NOTICEABLE => palette::good(),
        p if p < HEAVY => palette::warn(),
        _ => palette::bad(),
    }
}

#[cfg(test)]
mod tests;
