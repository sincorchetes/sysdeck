//! Drawing the boot analysis: the stages on top, and below the slowest units or the chain.

use std::time::Duration;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_core::boot::{Link, Summary};
use sysdeck_panel::palette;

use super::{clean, framed, muted};
use crate::{
    model::Analysis,
    panel::{Listing, ServicesPanel},
};

pub fn draw(panel: &mut ServicesPanel, frame: &mut Frame, area: Rect) {
    let view = &mut panel.boot;
    let title = t!(if view.user {
        "boot_title_user"
    } else {
        "boot_title"
    });
    let [head, body, keys] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(muted(&t!("boot_keys"))), keys);
    let analysis = match &view.result {
        None => return frame.render_widget(Paragraph::new(muted(&t!("boot_reading"))), body),
        Some(Err(reason)) => {
            let text = t!("boot_unreadable", error = clean(reason));
            return frame.render_widget(Paragraph::new(muted(&text)), body);
        }
        Some(Ok(analysis)) => analysis,
    };
    let block = framed(Some(title.into_owned()));
    let inner = block.inner(head);
    frame.render_widget(block, head);
    frame.render_widget(Paragraph::new(stages(analysis.summary.as_ref())), inner);

    let name = t!(match view.listing {
        Listing::Blame => "boot_blame",
        Listing::Chain => "boot_chain",
    });
    let block = framed(Some(name.into_owned()));
    let inner = block.inner(body);
    frame.render_widget(block, body);
    let mut lines = rows(analysis, view.listing);
    if lines.is_empty() {
        lines.push(muted(&t!("boot_empty")));
    }
    view.scroll.show(frame, inner, lines);
}

fn stages(summary: Option<&Summary>) -> Line<'static> {
    let Some(summary) = summary else {
        return muted(&t!("boot_unfinished"));
    };
    let mut spans = Vec::new();
    for (phase, took) in &summary.phases {
        spans.push(Span::styled(
            format!(" {} ", t!(phase.name())),
            Style::new().fg(palette::muted()),
        ));
        spans.push(Span::styled(
            format!("{} ", duration(*took)),
            Style::new().fg(palette::text()),
        ));
    }
    spans.push(Span::styled(
        format!("  {} {}", t!("boot_total"), duration(summary.total)),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    ));
    Line::from(spans)
}

fn rows(analysis: &Analysis, listing: Listing) -> Vec<Line<'static>> {
    match listing {
        Listing::Blame => analysis
            .blame
            .iter()
            .map(|(name, took)| {
                Line::from(vec![
                    Span::styled(
                        format!(" {:>10}  ", duration(*took)),
                        Style::new().fg(palette::accent()),
                    ),
                    Span::styled(clean(name), Style::new().fg(palette::text())),
                ])
            })
            .collect(),
        Listing::Chain => analysis
            .chain
            .iter()
            .enumerate()
            .map(|(depth, link)| step(depth, link))
            .collect(),
    }
}

fn step(depth: usize, link: &Link) -> Line<'static> {
    let mut spans = vec![
        Span::styled(
            format!(" {}{}", "  ".repeat(depth.min(16)), clean(&link.name)),
            Style::new().fg(palette::text()),
        ),
        Span::styled(
            format!("  @{}", duration(link.at)),
            Style::new().fg(palette::muted()),
        ),
    ];
    if link.took > 0 {
        spans.push(Span::styled(
            format!("  +{}", duration(link.took)),
            Style::new().fg(palette::warn()),
        ));
    }
    Line::from(spans)
}

/// Microseconds as `systemd-analyze` says them: "850ms", "3.214s", "1min 2.500s".
pub(super) fn duration(micros: u64) -> String {
    let span = Duration::from_micros(micros);
    let (seconds, millis) = (span.as_secs(), span.subsec_millis());
    match seconds {
        0 => format!("{millis}ms"),
        1..60 => format!("{seconds}.{millis:03}s"),
        _ => format!("{}min {}.{millis:03}s", seconds / 60, seconds % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_are_said_in_the_units_that_fit() {
        assert_eq!(duration(850_000), "850ms");
        assert_eq!(duration(3_214_000), "3.214s");
        assert_eq!(duration(62_500_000), "1min 2.500s");
    }
}
