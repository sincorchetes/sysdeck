//! One package, open: what it is, its versions and its description.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_packagekit::{Details, Package};
use sysdeck_panel::{human_bytes, palette};

use super::{cell, muted};
use crate::panel::{PackagesPanel, installed};

/// Most versions shown at once; the cursor brings the others into view.
const VERSIONS: usize = 8;

pub(super) fn draw(panel: &mut PackagesPanel, frame: &mut Frame, area: Rect) {
    let Some(open) = &mut panel.open else {
        return;
    };
    let versions = open.versions();
    let top = (open.cursor + 1).saturating_sub(VERSIONS);
    let mut shown = vec![muted(&t!("versions", count = versions.len()))];
    shown.extend(
        versions
            .iter()
            .enumerate()
            .skip(top)
            .take(VERSIONS)
            .map(|(at, p)| version(p, at == open.cursor)),
    );
    let tall = u16::try_from(shown.len()).unwrap_or(u16::MAX);
    let [title, list, _, text] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(tall),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(area);
    let bold = Style::new()
        .fg(palette::accent())
        .add_modifier(Modifier::BOLD);
    frame.render_widget(
        Paragraph::new(Line::styled(open.package.id.name().to_owned(), bold)),
        title,
    );
    frame.render_widget(Paragraph::new(shown), list);
    let lines = match &open.about {
        None => vec![muted(&t!("loading_about"))],
        Some(Err(reason)) => vec![Line::styled(
            t!("failed", error = reason).into_owned(),
            Style::new().fg(palette::bad()),
        )],
        Some(Ok(about)) => described(&open.package, &about.details),
    };
    open.scroll.show(frame, text, lines);
}

fn version(package: &Package, selected: bool) -> Line<'static> {
    let state = if installed(package) {
        t!("is_installed").into_owned()
    } else {
        String::new()
    };
    let line = Line::from(vec![
        Span::styled(
            if selected { "> " } else { "  " },
            Style::new().fg(palette::accent()),
        ),
        Span::styled(
            cell(package.id.version(), 26),
            Style::new().fg(palette::text()),
        ),
        Span::styled(
            cell(package.id.arch(), 10),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(
            cell(package.id.source(), 22),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(state, Style::new().fg(palette::good())),
    ]);
    if selected {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

fn field(label: &str, value: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label:<12}"), Style::new().fg(palette::muted())),
        Span::styled(value.to_owned(), Style::new().fg(palette::text())),
    ])
}

fn described(package: &Package, details: &Details) -> Vec<Line<'static>> {
    let summary = if details.summary.is_empty() {
        &package.summary
    } else {
        &details.summary
    };
    let mut lines = vec![field(&t!("field_summary"), summary)];
    if !details.license.is_empty() {
        lines.push(field(&t!("field_license"), &details.license));
    }
    if details.size > 0 {
        lines.push(field(&t!("field_size"), &human_bytes(details.size)));
    }
    if !details.url.is_empty() {
        lines.push(field(&t!("field_url"), &details.url));
    }
    if !details.description.is_empty() {
        lines.push(Line::raw(""));
        lines.extend(details.description.lines().map(|l| Line::raw(l.to_owned())));
    }
    lines
}
