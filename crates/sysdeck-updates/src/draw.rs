//! Drawing the Updates panel: the list, the question before a change, and the text of one update.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_packagekit::{Progress, Restart, Status};
use sysdeck_panel::palette;

use crate::{
    model::Update,
    panel::{Confirm, Stage, State, UpdatesPanel},
};

const CONFIRM_WIDTH: u16 = 72;

pub fn draw(panel: &mut UpdatesPanel, frame: &mut Frame, area: Rect) {
    if let Some(update) = panel.detail.clone() {
        draw_detail(panel, frame, area, &update);
        return;
    }
    let banner = if panel.declarative() { 3 } else { 0 };
    let [head, note, body, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(banner),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(header(panel)), head);
    if banner > 0 {
        frame.render_widget(
            Paragraph::new(t!("declarative").into_owned())
                .style(Style::new().fg(palette::warn()))
                .wrap(Wrap { trim: true }),
            note,
        );
    }
    frame.render_widget(Paragraph::new(footer(panel)), foot);
    match &panel.state {
        State::Idle | State::Loading => {
            frame.render_widget(Paragraph::new(muted(&t!("loading"))), body);
        }
        State::Unavailable => {
            let lines = vec![
                Line::styled(
                    t!("unavailable").into_owned(),
                    Style::new().fg(palette::bad()),
                ),
                Line::raw(""),
                muted(&t!("unavailable_why")),
            ];
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), body);
        }
        State::Failed(reason) => {
            let text = t!("failed", error = reason).into_owned();
            frame.render_widget(
                Paragraph::new(Line::styled(text, Style::new().fg(palette::bad())))
                    .wrap(Wrap { trim: true }),
                body,
            );
        }
        State::Ready if panel.visible().is_empty() => {
            let said = if panel.updates.is_empty() {
                t!("none")
            } else {
                t!("none_security")
            };
            frame.render_widget(Paragraph::new(muted(&said)), body);
        }
        State::Ready => {
            let width = usize::from(body.width);
            let lines: Vec<Line> = panel
                .visible()
                .iter()
                .enumerate()
                .map(|(at, u)| {
                    row(
                        u,
                        panel.marked.contains(u.id()),
                        at == panel.selected,
                        width,
                    )
                })
                .collect();
            panel
                .scroll
                .reveal(panel.selected, usize::from(body.height));
            panel.scroll.show(frame, body, lines);
        }
    }
    if let Stage::Confirming(confirm) = &panel.stage {
        draw_confirm(frame, area, confirm);
    }
}

fn header(panel: &UpdatesPanel) -> Line<'static> {
    let mut parts = vec![t!("header_count", count = panel.updates.len()).into_owned()];
    if !panel.marked.is_empty() {
        parts.push(t!("header_marked", count = panel.marked.len()).into_owned());
    }
    if panel.security_only {
        parts.push(t!("header_security").into_owned());
    }
    if let Some(daemon) = &panel.daemon {
        parts.push(t!("header_backend", backend = daemon.backend).into_owned());
    }
    muted(&parts.join("  \u{b7}  "))
}

fn footer(panel: &UpdatesPanel) -> Line<'static> {
    match &panel.stage {
        Stage::Planning(_) => return muted(&t!("planning")),
        Stage::Working(_) => {
            let doing = panel
                .progress
                .map_or_else(|| t!("starting").into_owned(), describe_progress);
            let text = format!("{doing}  \u{b7}  {}", t!("key_cancel_short"));
            return Line::styled(text, Style::new().fg(palette::accent()));
        }
        _ => {}
    }
    if let Some((text, good)) = &panel.notice {
        let color = if *good {
            palette::good()
        } else {
            palette::bad()
        };
        return Line::styled(text.clone(), Style::new().fg(color));
    }
    if panel.state == State::Ready && !panel.visible().is_empty() {
        return muted(&t!(
            "position",
            at = panel.selected + 1,
            all = panel.visible().len()
        ));
    }
    Line::raw("")
}

fn describe_progress(progress: Progress) -> String {
    let status = describe_status(progress.status);
    match progress.percent {
        Some(percent) => format!("{status} {percent}%"),
        None => status,
    }
}

fn describe_status(status: Status) -> String {
    match status {
        Status::Waiting => t!("status_waiting"),
        Status::Querying => t!("status_querying"),
        Status::Refreshing => t!("status_refreshing"),
        Status::Downloading => t!("status_downloading"),
        Status::Installing => t!("status_installing"),
        Status::Removing => t!("status_removing"),
        Status::Updating => t!("status_updating"),
        Status::Checking => t!("status_checking"),
        Status::Committing => t!("status_committing"),
        Status::WaitingForAuthorization => t!("status_authorization"),
        Status::Finished => t!("status_finished"),
        Status::Other => t!("status_working"),
    }
    .into_owned()
}

/// How an update's urgency is told in the list.
pub fn describe_urgency(urgency: u8) -> String {
    match urgency {
        7.. => t!("urgency_critical"),
        6 => t!("urgency_security"),
        5 => t!("urgency_important"),
        4 => t!("urgency_bugfix"),
        3 => t!("urgency_normal"),
        2 => t!("urgency_enhancement"),
        _ => t!("urgency_low"),
    }
    .into_owned()
}

fn describe_restart(restart: Restart) -> String {
    match restart {
        Restart::None => t!("restart_none"),
        Restart::Application => t!("restart_application"),
        Restart::Session => t!("restart_session"),
        Restart::System => t!("restart_system"),
    }
    .into_owned()
}

fn urgency_color(urgency: u8) -> Color {
    match urgency {
        6.. => palette::bad(),
        4..=5 => palette::warn(),
        3 => palette::text(),
        _ => palette::muted(),
    }
}

fn row(update: &Update, marked: bool, selected: bool, width: usize) -> Line<'static> {
    let color = urgency_color(update.urgency());
    let id = update.id();
    let fixed = 4 + 11 + 26 + 18 + 2;
    let summary: String = update
        .package
        .summary
        .chars()
        .take(width.saturating_sub(fixed).max(10))
        .collect();
    let cell = |text: &str, wide: usize| -> String {
        let shown: String = text.chars().take(wide - 2).collect();
        format!("{shown:<wide$}")
    };
    let line = Line::from(vec![
        Span::styled(
            if marked { "[x] " } else { "[ ] " },
            Style::new().fg(palette::accent()),
        ),
        Span::styled(
            cell(&describe_urgency(update.urgency()), 11),
            Style::new().fg(color),
        ),
        Span::styled(cell(id.name(), 26), Style::new().fg(palette::accent())),
        Span::styled(cell(id.version(), 18), Style::new().fg(palette::muted())),
        Span::styled(summary, Style::new().fg(palette::text())),
    ]);
    if selected {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

/// The question before a change: what it would do, and the restart it asks for.
fn draw_confirm(frame: &mut Frame, area: Rect, confirm: &Confirm) {
    let plan = &confirm.plan;
    let mut lines = vec![
        Line::styled(
            format!(" {}", t!("confirm_question", count = confirm.ids.len())),
            Style::new()
                .fg(palette::text())
                .add_modifier(Modifier::BOLD),
        ),
        Line::raw(""),
        Line::styled(
            format!(
                " {}",
                t!(
                    "confirm_plan",
                    updating = plan.updating,
                    installing = plan.installing,
                    removing = plan.removing.len()
                )
            ),
            Style::new().fg(palette::text()),
        ),
    ];
    if !plan.removing.is_empty() {
        let names: Vec<&str> = plan.removing.iter().take(8).map(String::as_str).collect();
        let more = plan.removing.len().saturating_sub(names.len());
        let mut text = t!("confirm_removing", names = names.join(", ")).into_owned();
        if more > 0 {
            text.push_str(&t!("confirm_more", count = more));
        }
        lines.push(Line::styled(
            format!(" {text}"),
            Style::new().fg(palette::warn()),
        ));
    }
    if plan.is_empty() {
        lines.push(muted(&format!(" {}", t!("confirm_nothing"))));
    }
    if confirm.restart != Restart::None {
        lines.push(Line::styled(
            format!(" {}", describe_restart(confirm.restart)),
            Style::new().fg(palette::warn()),
        ));
    }
    lines.push(Line::raw(""));
    lines.push(muted(&format!(" {}", t!("confirm_hint"))));

    let width = CONFIRM_WIDTH.min(area.width);
    let height = u16::try_from(lines.len() + 2)
        .unwrap_or(u16::MAX)
        .min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let block = Block::bordered()
        .title(format!(" {} ", t!("confirm_title")))
        .border_style(Style::new().fg(palette::accent()));
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        rect,
    );
}

fn field(label: &str, value: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label:<12}"), Style::new().fg(palette::muted())),
        Span::styled(value.to_owned(), Style::new().fg(palette::text())),
    ])
}

fn draw_detail(panel: &mut UpdatesPanel, frame: &mut Frame, area: Rect, update: &Update) {
    let [head, body] = Layout::vertical([Constraint::Length(2), Constraint::Min(0)]).areas(area);
    let id = update.id();
    let title = Line::styled(
        format!("{} {}", id.name(), id.version()),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    );
    frame.render_widget(Paragraph::new(vec![title, muted(&t!("detail_hint"))]), head);

    let mut lines = vec![
        field(&t!("detail_urgency"), &describe_urgency(update.urgency())),
        field(&t!("detail_summary"), &update.package.summary),
        field(&t!("detail_from"), id.source()),
        field(&t!("detail_restart"), &describe_restart(update.restart())),
    ];
    if let Some(detail) = &update.detail {
        if !detail.issued.is_empty() {
            lines.push(field(&t!("detail_issued"), &detail.issued));
        }
        if !detail.updated.is_empty() {
            lines.push(field(&t!("detail_updated"), &detail.updated));
        }
        for cve in &detail.cves {
            lines.push(field(&t!("detail_cve"), cve));
        }
        for bug in &detail.bugs {
            lines.push(field(&t!("detail_bug"), bug));
        }
        if !detail.text.is_empty() {
            lines.push(Line::raw(""));
            lines.extend(detail.text.lines().map(|l| Line::raw(l.to_owned())));
        }
        if !detail.changelog.is_empty() {
            lines.push(Line::raw(""));
            lines.push(muted(&t!("detail_changelog")));
            lines.extend(detail.changelog.lines().map(muted));
        }
    } else {
        lines.push(Line::raw(""));
        lines.push(muted(&t!("detail_none")));
    }
    panel.detail_scroll.show(frame, body, lines);
}

fn muted(text: &str) -> Line<'static> {
    Line::styled(text.to_owned(), Style::new().fg(palette::muted()))
}

#[cfg(test)]
mod tests;
