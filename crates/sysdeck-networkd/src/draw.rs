//! Drawing: the interfaces, and what the one under the cursor has.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_panel::{Backdrop, palette};

use crate::{
    bus::{Action, Failure},
    model::Link,
    panel::NetworkdPanel,
};

pub fn draw(panel: &NetworkdPanel, frame: &mut Frame, area: Rect) {
    let message = match &panel.links {
        None => Some(t!("loading").into_owned()),
        Some(Err(Failure::NotRunning)) => Some(t!("not_running").into_owned()),
        Some(Err(Failure::Other(reason))) => Some(t!("failed", reason = reason).into_owned()),
        Some(Ok(links)) if links.is_empty() => Some(t!("none").into_owned()),
        Some(Ok(_)) => None,
    };
    if let Some(message) = message {
        let text = Paragraph::new(message).wrap(Wrap { trim: true });
        return frame.render_widget(text, area);
    }
    let [list, detail, foot] = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(8),
        Constraint::Length(2),
    ])
    .areas(area);
    draw_list(panel, frame, list);
    if let Some(link) = panel.selected() {
        let text = Paragraph::new(detail_lines(link)).wrap(Wrap { trim: true });
        frame.render_widget(text, detail);
    }
    let note = Paragraph::new(panel.note.clone().unwrap_or_default()).wrap(Wrap { trim: true });
    frame.render_widget(note.style(Style::new().fg(palette::muted())), foot);
    if let Some(action) = panel.asking {
        draw_question(frame, area, action, panel);
    }
}

fn draw_list(panel: &NetworkdPanel, frame: &mut Frame, area: Rect) {
    let lines = panel.rows().iter().enumerate().map(|(at, link)| {
        let line = Line::from(format!(
            "{:<16} {:<10} {:<12} {:<14} {}",
            link.name,
            link.kind,
            link.operational,
            link.administrative,
            link.addresses.first().map_or("", String::as_str),
        ));
        if at == panel.cursor {
            line.style(Style::new().add_modifier(Modifier::REVERSED))
        } else {
            line
        }
    });
    let height = usize::from(area.height);
    let offset = panel.cursor.saturating_sub(height.saturating_sub(1));
    let visible: Vec<_> = lines.skip(offset).take(height).collect();
    frame.render_widget(Paragraph::new(visible), area);
}

fn detail_lines(link: &Link) -> Vec<Line<'static>> {
    let list = |items: &[String]| items.join(", ");
    let file = link
        .file
        .clone()
        .unwrap_or_else(|| t!("no_file").into_owned());
    let mut lines = vec![
        Line::from(t!("addresses", list = list(&link.addresses))),
        Line::from(t!("gateways", list = list(&link.gateways))),
        Line::from(t!("dns", list = list(&link.dns))),
        Line::from(t!("file", path = file)),
    ];
    if link.written_by_netplan() {
        lines.push(Line::from(t!("by_netplan")).style(Style::new().fg(palette::accent())));
    }
    lines
}

fn draw_question(frame: &mut Frame, area: Rect, action: Action, panel: &NetworkdPanel) {
    let name = panel.selected().map_or("", |l| l.name.as_str());
    let question = match action {
        Action::Reconfigure(_) => t!("ask.reconfigure", name = name),
        Action::Renew(_) => t!("ask.renew", name = name),
        Action::Reload => t!("ask.reload"),
    };
    let (width, height) = (area.width.min(60), area.height.min(9));
    let boxed = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    frame.render_widget(Backdrop, boxed);
    let text = vec![Line::from(question), Line::from(t!("confirm"))];
    let paragraph = Paragraph::new(text)
        .wrap(Wrap { trim: true })
        .block(Block::bordered().border_style(Style::new().fg(palette::accent())));
    frame.render_widget(paragraph, boxed);
}
