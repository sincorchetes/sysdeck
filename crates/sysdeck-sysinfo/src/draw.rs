//! Drawing the Sysinfo panel: the logo and what the machine is on top, the weaknesses of its CPU
//! below, and what the kernel says about the one under the cursor.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::{Load, palette};

use crate::{
    kernel_view::{KernelState, release_lines, status_spans},
    logo,
    model::{Info, Status, Vulnerability, clean},
    panel::{SysinfoPanel, View},
};

pub fn draw(panel: &mut SysinfoPanel, frame: &mut Frame, area: Rect) {
    match &panel.status {
        Load::Idle | Load::Loading => text_only(frame, area, muted(&t!("loading"))),
        Load::Failed(error) => text_only(frame, area, bad(&t!("failed", error = error))),
        Load::Ready(_) => ready(panel, frame, area),
    }
}

fn text_only(frame: &mut Frame, area: Rect, line: Line<'static>) {
    frame.render_widget(Paragraph::new(line), area);
}

fn ready(panel: &mut SysinfoPanel, frame: &mut Frame, area: Rect) {
    let Some(info) = panel.info().cloned() else {
        return;
    };
    let top = top_lines(&info, &panel.kernel);
    let height = u16::try_from(top.len()).unwrap_or(u16::MAX);
    let [head, title, list, detail] = Layout::vertical([
        Constraint::Length(height.min(area.height)),
        Constraint::Length(2),
        Constraint::Min(0),
        Constraint::Length(2),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(top), head);
    if panel.view == View::Releases {
        let lines = release_lines(&info.kernel, &panel.kernel);
        frame.render_widget(
            Paragraph::new(lines),
            Rect::new(
                area.x,
                title.y,
                area.width,
                area.height.saturating_sub(title.y - area.y),
            ),
        );
        return;
    }
    frame.render_widget(Paragraph::new(heading_lines(&info)), title);
    if info.vulnerabilities.is_empty() {
        frame.render_widget(Paragraph::new(muted(&t!("no_vulnerabilities"))), list);
        return;
    }
    let lines: Vec<Line> = info
        .vulnerabilities
        .iter()
        .enumerate()
        .map(|(at, v)| row(v, at == panel.selected))
        .collect();
    panel
        .scroll
        .reveal(panel.selected, usize::from(list.height));
    panel.scroll.show_list(frame, list, lines, panel.selected);
    if let Some(v) = info.vulnerabilities.get(panel.selected) {
        frame.render_widget(Paragraph::new(muted(&v.detail)), detail);
    }
}

/// The logo beside what the machine is.
fn top_lines(info: &Info, kernel: &KernelState) -> Vec<Line<'static>> {
    let art = logo::of(&info.os.id);
    let width = art.iter().map(|l| l.chars().count()).max().unwrap_or(0) + 3;
    let facts = facts(info, kernel);
    (0..art.len().max(facts.len()))
        .map(|at| {
            let art_line = art.get(at).copied().unwrap_or("");
            let mut spans = vec![Span::styled(
                format!("{art_line:<width$}"),
                Style::new().fg(palette::accent()),
            )];
            spans.extend(facts.get(at).cloned().unwrap_or_default());
            Line::from(spans)
        })
        .collect()
}

fn fact(label: &str, value: String, color: Color) -> Vec<Span<'static>> {
    vec![
        Span::styled(format!("{label:<14}"), Style::new().fg(palette::muted())),
        Span::styled(value, Style::new().fg(color)),
    ]
}

fn facts(info: &Info, kernel: &KernelState) -> Vec<Vec<Span<'static>>> {
    let text = palette::text();
    let os = if info.os.version.is_empty() {
        clean(&info.os.name)
    } else {
        format!("{} {}", clean(&info.os.name), clean(&info.os.version))
    };
    let mut cpu = clean(&info.cpu.model);
    if info.cpu.threads > 0 {
        cpu.push_str(&format!(" ({})", t!("threads", count = info.cpu.threads)));
    }
    let mut facts = vec![
        fact(&t!("os"), os, text),
        fact(&t!("kernel"), clean(&info.kernel), text),
        status_spans(&info.kernel, kernel),
        fact(&t!("cpu"), cpu, text),
    ];
    if !info.packages.is_empty() {
        let counts: Vec<String> = info
            .packages
            .iter()
            .map(|c| format!("{} ({})", c.count, c.manager.name()))
            .collect();
        facts.push(fact(&t!("packages"), counts.join(", "), text));
    }
    if let Some(smt) = info.smt {
        let word = if smt { t!("smt_on") } else { t!("smt_off") };
        facts.push(fact(&t!("smt"), word.into_owned(), text));
    }
    if let Some(argument) = &info.mitigations_arg {
        let color = if info.mitigations_off() {
            palette::bad()
        } else {
            palette::warn()
        };
        facts.push(fact(
            &t!("command_line"),
            format!("mitigations={}", clean(argument)),
            color,
        ));
    }
    facts
}

/// The summary of the weaknesses, and what to say if the mitigations were turned off.
fn heading_lines(info: &Info) -> Vec<Line<'static>> {
    let count = |s: Status| info.count(s);
    let mut spans = vec![Span::styled(
        format!("{}  ", t!("vulnerabilities_title")),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )];
    for (status, color) in [
        (Status::Mitigated, palette::good()),
        (Status::NotAffected, palette::muted()),
        (Status::Vulnerable, palette::bad()),
        (Status::Unknown, palette::warn()),
    ] {
        if count(status) > 0 {
            spans.push(Span::styled(
                format!("{} {}   ", count(status), status_word(status)),
                Style::new().fg(color),
            ));
        }
    }
    let warning = if info.mitigations_off() {
        bad(&t!("mitigations_off"))
    } else {
        Line::raw("")
    };
    vec![Line::from(spans), warning]
}

fn status_word(status: Status) -> String {
    match status {
        Status::NotAffected => t!("status_not_affected"),
        Status::Mitigated => t!("status_mitigated"),
        Status::Vulnerable => t!("status_vulnerable"),
        Status::Unknown => t!("status_unknown"),
    }
    .into_owned()
}

fn status_color(status: Status) -> Color {
    match status {
        Status::NotAffected => palette::muted(),
        Status::Mitigated => palette::good(),
        Status::Vulnerable => palette::bad(),
        Status::Unknown => palette::warn(),
    }
}

fn row(vulnerability: &Vulnerability, selected: bool) -> Line<'static> {
    let line = Line::from(vec![
        Span::styled(
            format!(" {:<28}", vulnerability.name),
            Style::new().fg(palette::text()),
        ),
        Span::styled(
            status_word(vulnerability.status),
            Style::new().fg(status_color(vulnerability.status)),
        ),
    ]);
    if selected {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

fn muted(text: &str) -> Line<'static> {
    Line::styled(text.to_owned(), Style::new().fg(palette::muted()))
}

fn bad(text: &str) -> Line<'static> {
    Line::styled(text.to_owned(), Style::new().fg(palette::bad()))
}

#[cfg(test)]
mod tests;
