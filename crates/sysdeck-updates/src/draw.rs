//! Drawing the Updates panel: the list and the text of one update.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_packagekit::Restart;
use sysdeck_panel::palette;

mod confirm;
mod offline;

use confirm::draw_confirm;

use crate::{
    model::Update,
    panel::{Stage, State, UpdatesPanel},
};

pub fn draw(panel: &mut UpdatesPanel, frame: &mut Frame, area: Rect) {
    if let Some(activity) = &mut panel.activity {
        activity.draw(frame, area);
        return;
    }
    if let Some(update) = panel.detail.clone() {
        draw_detail(panel, frame, area, &update);
        return;
    }
    let waiting = offline::banner(panel);
    let banner = if panel.declarative() {
        3
    } else if waiting.is_some() {
        2
    } else {
        0
    };
    let [head, note, body, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(banner),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(header(panel)), head);
    if let Some(line) = waiting.filter(|_| !panel.declarative()) {
        frame.render_widget(Paragraph::new(line).wrap(Wrap { trim: true }), note);
    } else if banner > 0 {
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
            panel.scroll.show_list(frame, body, lines, panel.selected);
        }
    }
    if let Stage::Confirming(confirm) = &panel.stage {
        draw_confirm(frame, area, confirm, panel.whole());
    } else if panel.stage == Stage::AskingUnschedule {
        offline::draw_unschedule(frame, area);
    } else if panel.stage == Stage::ByHand {
        offline::draw_by_hand(frame, area);
    }
}

fn header(panel: &UpdatesPanel) -> Line<'static> {
    // Until the list has arrived there is no count to give: zero would say it is up to date.
    let mut parts = vec![];
    if panel.state == State::Ready {
        parts.push(t!("header_count", count = panel.updates.len()).into_owned());
    }
    if !panel.marked.is_empty() {
        parts.push(t!("header_marked", count = panel.marked.len()).into_owned());
    }
    if panel.whole() {
        parts.push(t!("header_whole").into_owned());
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
    if matches!(panel.stage, Stage::Planning(_)) {
        return muted(&t!("planning"));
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
    ];
    if let Some(detail) = &update.detail {
        let restart = describe_restart(detail.restart);
        lines.push(field(&t!("detail_restart"), &restart));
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
        let said = if panel.asking.contains(id) {
            t!("detail_asking")
        } else {
            t!("detail_none")
        };
        lines.push(muted(&said));
    }
    panel.detail_scroll.show(frame, body, lines);
}

fn muted(text: &str) -> Line<'static> {
    Line::styled(text.to_owned(), Style::new().fg(palette::muted()))
}

#[cfg(test)]
mod tests;
