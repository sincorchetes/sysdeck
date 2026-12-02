//! The machine's CPU history above the meters, as a braille graph under a title line.

use ratatui::{style::Style, text::Line};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{graph, history::History, meters::level};

/// Rows of the graph itself, not counting its title.
pub const GRAPH_ROWS: usize = 3;

const FULL: f64 = 100.0;

/// The mean use of the cores that have a reading, `None` when none has.
pub fn average(cores: &[Option<f64>]) -> Option<f64> {
    let known: Vec<f64> = cores.iter().flatten().copied().collect();
    (!known.is_empty()).then(|| known.iter().sum::<f64>() / known.len() as f64)
}

/// The title with the latest figure, then the graph, `width` cells wide.
pub fn lines(history: &History, width: usize) -> Vec<Line<'static>> {
    let percent = format!("{:.1}", history.latest().unwrap_or_default());
    let mut lines = vec![Line::styled(
        t!("graph.cpu", percent = percent).into_owned(),
        Style::new().fg(palette::muted()),
    )];
    lines.extend(graph::lines(
        history.values(),
        FULL,
        width,
        GRAPH_ROWS,
        level,
    ));
    lines
}

#[cfg(test)]
mod tests;
