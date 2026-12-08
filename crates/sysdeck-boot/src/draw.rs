//! Drawing of the Boot panel: how the machine started, the tabs and the list of the open one.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Paragraph, Tabs, Wrap},
};
use rust_i18n::t;
use sysdeck_panel::{Backdrop, palette};

use crate::{
    bus::{Choice, Next},
    job::Snapshot,
    panel::{BootPanel, Handoff},
    read::SecureBoot,
    rows,
    tabs::{Tab, is_grub},
};

pub fn draw(panel: &BootPanel, frame: &mut Frame, area: Rect) {
    let Some(data) = &panel.data else {
        frame.render_widget(Paragraph::new(t!("loading")), area);
        return;
    };
    let facts = facts(data);
    let [top, bar, list, foot] = Layout::vertical([
        Constraint::Length(facts.len() as u16 + 1),
        Constraint::Length(2),
        Constraint::Min(0),
        Constraint::Length(2),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(facts), top);
    frame.render_widget(tab_bar(panel.tab, data.firmware.uefi), bar);
    draw_rows(panel, data, frame, list);
    let note = Paragraph::new(panel.note.clone().unwrap_or_default()).wrap(Wrap { trim: true });
    frame.render_widget(note.style(Style::new().fg(palette::muted())), foot);
    draw_box(panel, frame, area);
}

fn draw_box(panel: &BootPanel, frame: &mut Frame, area: Rect) {
    if let Some(choice) = &panel.asking {
        draw_question(frame, area, vec![question(choice)]);
    }
    match &panel.handoff {
        Some(Handoff::Typing(_, form)) => form.draw(frame, area),
        Some(Handoff::Write(command)) => {
            let mut lines = vec![t!("ask.write", command = command.line).into_owned()];
            lines.extend(command.warning.map(|key| t!(key).into_owned()));
            draw_question(frame, area, lines);
        }
        None => {}
    }
}

fn tab_bar(active: Tab, uefi: bool) -> Tabs<'static> {
    let all = Tab::all(uefi);
    let selected = all.iter().position(|t| *t == active).unwrap_or(0);
    Tabs::new(all.iter().map(|t| t!(t.key()).into_owned()))
        .select(selected)
        .style(Style::new().fg(palette::muted()))
        .highlight_style(
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        )
        .divider("│")
}

fn secure_boot(state: SecureBoot) -> Line<'static> {
    let (key, color) = match state {
        SecureBoot::Enabled => ("secure.enabled", palette::good()),
        SecureBoot::Disabled => ("secure.disabled", palette::warn()),
        SecureBoot::SetupMode => ("secure.setup", palette::warn()),
        SecureBoot::Unknown => ("secure.unknown", palette::muted()),
    };
    Line::from(t!("secure_boot", state = t!(key))).style(Style::new().fg(color))
}

fn facts(data: &Snapshot) -> Vec<Line<'static>> {
    let firmware = &data.firmware;
    let mode = if firmware.uefi { "UEFI" } else { "BIOS" };
    let loader = firmware.loader.clone();
    let loader = loader.unwrap_or_else(|| t!("unknown").into_owned());
    let mut lines = vec![Line::from(t!("firmware", mode = mode))];
    if firmware.uefi {
        lines.push(secure_boot(firmware.secure_boot));
    }
    lines.push(Line::from(t!("loader", name = loader)));
    if let Some(entry) = &firmware.default {
        lines.push(default_line(entry, data));
    }
    if let Some(next) = &data.next {
        lines.push(next_line(next));
    }
    lines
}

/// The loader may still name as default an entry that is gone.
fn default_line(entry: &str, data: &Snapshot) -> Line<'static> {
    let gone = !is_grub(data)
        && data
            .next
            .as_ref()
            .is_some_and(|n| !n.entries.is_empty() && !n.entries.iter().any(|e| e == entry));
    let line = t!("default_entry", entry = entry);
    if gone {
        let warning = format!("{line} {}", t!("gone"));
        return Line::from(warning).style(Style::new().fg(palette::warn()));
    }
    Line::from(line)
}

fn next_line(next: &Next) -> Line<'static> {
    let what = match (&next.entry, next.firmware_setup) {
        (_, true) => t!("next.setup").into_owned(),
        (Some(entry), false) => entry.clone(),
        (None, false) => t!("next.usual").into_owned(),
    };
    Line::from(t!("next_boot", what = what)).style(Style::new().fg(palette::accent()))
}

fn draw_rows(panel: &BootPanel, data: &Snapshot, frame: &mut Frame, area: Rect) {
    let rows = panel.rows();
    if rows.is_empty() {
        let key = rows::empty(panel.tab, data);
        let text = Paragraph::new(t!(key)).wrap(Wrap { trim: true });
        return frame.render_widget(text.style(Style::new().fg(palette::muted())), area);
    }
    let lines = rows.into_iter().enumerate().map(|(at, row)| {
        let line = Line::from(row);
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

fn question(choice: &Choice) -> String {
    match choice {
        Choice::Entry(entry) => t!("ask.entry", entry = entry),
        Choice::FirmwareSetup => t!("ask.setup"),
        Choice::Nothing => t!("ask.cancel"),
    }
    .into_owned()
}

fn draw_question(frame: &mut Frame, area: Rect, mut lines: Vec<String>) {
    lines.push(t!("confirm").into_owned());
    let (width, height) = (area.width.min(72), area.height.min(12));
    let boxed = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    frame.render_widget(Backdrop, boxed);
    let text: Vec<Line> = lines.into_iter().map(Line::from).collect();
    let paragraph = Paragraph::new(text)
        .wrap(Wrap { trim: true })
        .block(Block::bordered().border_style(Style::new().fg(palette::accent())));
    frame.render_widget(paragraph, boxed);
}
