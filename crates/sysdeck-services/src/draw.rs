//! Drawing the Services panel: the list on the left, what the one under the cursor is on the
//! right, or the timers in a table.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};
use rust_i18n::t;
use sysdeck_core::{dbus::UnitState, units::ServiceEntry};
use sysdeck_panel::palette;

use crate::{
    model::Scope,
    panel::{ServicesPanel, View},
};

mod audit;
mod boot;
mod timers;

pub fn draw(panel: &mut ServicesPanel, frame: &mut Frame, area: Rect) {
    let [body, foot] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);
    frame.render_widget(Paragraph::new(footer(panel)), foot);
    if let Some(reason) = &panel.error {
        let text = t!("unreadable", error = clean(reason));
        frame.render_widget(Paragraph::new(muted(&text)), body);
        return;
    }
    if panel.snapshot.is_none() {
        frame.render_widget(Paragraph::new(muted(&t!("loading"))), body);
        return;
    }
    let [head, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(body);
    frame.render_widget(Paragraph::new(header(panel)), head);
    match panel.view {
        View::Timers => timers::draw(panel, frame, body),
        View::Services => draw_services(panel, frame, body),
        View::Boot => boot::draw(panel, frame, body),
        View::Audit => audit::draw(panel, frame, body),
    }
}

fn framed(title: Option<String>) -> Block<'static> {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(palette::muted()));
    match title {
        Some(title) => block.title(Span::styled(
            format!(" {title} "),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        )),
        None => block,
    }
}

fn draw_services(panel: &mut ServicesPanel, frame: &mut Frame, body: Rect) {
    let [list, detail] =
        Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(body);
    let inner = framed(None).inner(list);
    frame.render_widget(framed(None), list);
    let services = panel.visible();
    if services.is_empty() {
        frame.render_widget(Paragraph::new(muted(&t!("none"))), inner);
    } else {
        let cursor = panel.cursor();
        let lines: Vec<Line> = services
            .iter()
            .enumerate()
            .map(|(at, s)| row(s, at == cursor, usize::from(inner.width)))
            .collect();
        panel.scroll.reveal(cursor, usize::from(inner.height));
        panel.scroll.show_list(frame, inner, lines, cursor);
    }
    draw_detail(panel, frame, detail);
}

/// Every row says whose manager the service belongs to, so the user's and the system's are
/// never mixed up, whatever is listed.
fn row(service: &ServiceEntry, selected: bool, width: usize) -> Line<'static> {
    let name_width = width.saturating_sub(32).clamp(12, 48);
    let mut spans = vec![
        Span::styled(" \u{25cf} ", Style::new().fg(state_color(service))),
        Span::styled(
            format!("{:<name_width$}", fit(&service.name, name_width)),
            Style::new().fg(palette::text()),
        ),
        Span::styled(
            format!(" {:<9}", service.enabled.as_deref().unwrap_or("-")),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(
            format!(" {}", service.sub),
            Style::new().fg(palette::muted()),
        ),
    ];
    let tag = if service.user {
        t!("tag_user")
    } else {
        t!("tag_system")
    };
    spans.push(Span::styled(
        format!("  {tag}"),
        Style::new().fg(palette::accent()),
    ));
    let line = Line::from(spans);
    if selected {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

fn state_color(service: &ServiceEntry) -> Color {
    match service.active {
        UnitState::Active => palette::good(),
        UnitState::Failed => palette::bad(),
        UnitState::Activating | UnitState::Deactivating | UnitState::Reloading => palette::warn(),
        _ => palette::muted(),
    }
}

fn draw_detail(panel: &ServicesPanel, frame: &mut Frame, area: Rect) {
    let Some(service) = panel.current() else {
        return;
    };
    let block = framed(Some(fit(
        &service.name,
        usize::from(area.width).saturating_sub(4),
    )));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let mut lines = vec![
        Line::styled(
            format!(" {}", service.description),
            Style::new().fg(palette::text()),
        ),
        Line::raw(""),
        field(
            "state",
            &format!("{} ({})", state_name(&service.active), service.sub),
            state_color(service),
        ),
        field(
            "manager",
            &t!(if service.user {
                "tag_user"
            } else {
                "tag_system"
            }),
            palette::accent(),
        ),
        field("load", &service.load, palette::text()),
        field(
            "boot",
            service.enabled.as_deref().unwrap_or("-"),
            palette::text(),
        ),
    ];
    if service.is_masked() {
        lines.push(muted(&t!("masked_note")));
    }
    lines.push(Line::raw(""));
    lines.push(muted(&t!("actions_hint")));
    frame.render_widget(Paragraph::new(lines), inner);
}

fn field(key: &str, value: &str, color: Color) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!(" {:<9}", t!(key)),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(value.to_owned(), Style::new().fg(color)),
    ])
}

fn state_name(state: &UnitState) -> String {
    match state {
        UnitState::Active => "active".into(),
        UnitState::Reloading => "reloading".into(),
        UnitState::Inactive => "inactive".into(),
        UnitState::Failed => "failed".into(),
        UnitState::Activating => "activating".into(),
        UnitState::Deactivating => "deactivating".into(),
        UnitState::Maintenance => "maintenance".into(),
        UnitState::Other(other) => fit(other, 20),
    }
}

/// The target this manager starts into and the one it is in, for the services shown: the
/// user's own manager when only its services are listed, else the system's.
fn header(panel: &ServicesPanel) -> Line<'static> {
    let Some(snapshot) = &panel.snapshot else {
        return Line::raw("");
    };
    let targets = match panel.scope {
        Scope::User => snapshot.user.as_ref(),
        _ => snapshot.system.as_ref(),
    };
    let unknown = t!("no_target").into_owned();
    let (default, current) = targets.map_or((unknown.clone(), unknown.clone()), |t| {
        (
            fit(&t.default, 40),
            t.current.as_deref().map_or(unknown.clone(), |c| fit(c, 40)),
        )
    });
    Line::from(vec![
        Span::styled(
            format!(" {}: ", t!("default_target")),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(
            default,
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("   {}: ", t!("current_target")),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(
            current,
            Style::new()
                .fg(palette::good())
                .add_modifier(Modifier::BOLD),
        ),
    ])
}

fn footer(panel: &ServicesPanel) -> Line<'static> {
    if let Some(pending) = &panel.pending {
        return Line::styled(
            format!(" {} (y/n)", clean(&pending.question)),
            Style::new().fg(palette::warn()),
        );
    }
    if let Some((text, good)) = &panel.notice {
        let color = if *good {
            palette::good()
        } else {
            palette::bad()
        };
        return Line::styled(format!(" {}", clean(text)), Style::new().fg(color));
    }
    let mut parts = vec![
        t!(panel.scope.key()).into_owned(),
        t!(panel.show.key()).into_owned(),
    ];
    if !panel.search.is_empty() {
        parts.push(t!("searching", text = clean(&panel.search)).into_owned());
    }
    muted(&parts.join("  \u{b7}  "))
}

fn fit(text: &str, width: usize) -> String {
    text.chars().take(width).collect()
}

fn muted(text: &str) -> Line<'static> {
    Line::styled(format!(" {text}"), Style::new().fg(palette::muted()))
}

fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests;
