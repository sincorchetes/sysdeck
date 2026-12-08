//! Drawing of the Boot panel: how the machine started, then the entries.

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
    bus::{Choice, Next},
    job::Snapshot,
    panel::{BootPanel, Handoff},
    read::{Firmware, SecureBoot},
};

pub fn draw(panel: &BootPanel, frame: &mut Frame, area: Rect) {
    let Some(data) = &panel.data else {
        frame.render_widget(Paragraph::new(t!("loading")), area);
        return;
    };
    let facts = facts(data);
    let [top, list, foot] = Layout::vertical([
        Constraint::Length(facts.len() as u16 + 3),
        Constraint::Min(0),
        Constraint::Length(2),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(facts).wrap(Wrap { trim: true }), top);
    draw_entries(panel, data, frame, list);
    let note = Paragraph::new(panel.note.clone().unwrap_or_default()).wrap(Wrap { trim: true });
    frame.render_widget(note.style(Style::new().fg(palette::muted())), foot);
    if let Some(choice) = &panel.asking {
        draw_question(frame, area, &question(choice));
    }
    match &panel.handoff {
        Some(Handoff::Timeout(form)) => form.draw(frame, area),
        Some(Handoff::Write(command)) => {
            draw_question(frame, area, &t!("ask.write", command = command));
        }
        None => {}
    }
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
    let Firmware {
        uefi,
        secure_boot: secure,
        loader,
        default,
        parameters,
        ..
    } = &data.firmware;
    let mode = if *uefi { "UEFI" } else { "BIOS" };
    let loader = loader.clone().unwrap_or_else(|| t!("unknown").into_owned());
    let mut lines = vec![Line::from(t!("firmware", mode = mode))];
    if *uefi {
        lines.push(secure_boot(*secure));
    }
    lines.push(Line::from(t!("loader", name = loader)));
    if let Some(entry) = default {
        lines.push(default_line(entry, data.next.as_ref()));
    }
    if let Some(next) = &data.next {
        lines.push(next_line(next));
    }
    lines.push(Line::from(t!("parameters", words = parameters.join(" "))));
    lines
}

/// The loader may still name as default an entry that is gone.
fn default_line(entry: &str, next: Option<&Next>) -> Line<'static> {
    let gone = next.is_some_and(|n| !n.entries.is_empty() && !n.entries.iter().any(|e| e == entry));
    let line = Line::from(t!("default_entry", entry = entry));
    if gone {
        let warning = format!("{line} {}", t!("gone"));
        return Line::from(warning).style(Style::new().fg(palette::warn()));
    }
    line
}

fn next_line(next: &Next) -> Line<'static> {
    let what = match (&next.entry, next.firmware_setup) {
        (_, true) => t!("next.setup").into_owned(),
        (Some(entry), false) => entry.clone(),
        (None, false) => t!("next.usual").into_owned(),
    };
    Line::from(t!("next_boot", what = what)).style(Style::new().fg(palette::accent()))
}

fn draw_entries(panel: &BootPanel, data: &Snapshot, frame: &mut Frame, area: Rect) {
    if panel.entries().is_empty() {
        let text = Paragraph::new(t!("no_entries")).wrap(Wrap { trim: true });
        return frame.render_widget(text.style(Style::new().fg(palette::muted())), area);
    }
    let lines = panel.entries().iter().enumerate().map(|(at, entry)| {
        let mut text = entry.clone();
        if data.firmware.booted.as_ref() == Some(entry) {
            text = format!("{text}  {}", t!("booted"));
        }
        let line = Line::from(text);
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

fn draw_question(frame: &mut Frame, area: Rect, question: &str) {
    let (width, height) = (area.width.min(60), area.height.min(9));
    let boxed = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    frame.render_widget(Backdrop, boxed);
    let text = vec![Line::from(question.to_owned()), Line::from(t!("confirm"))];
    let paragraph = Paragraph::new(text)
        .wrap(Wrap { trim: true })
        .block(Block::bordered().border_style(Style::new().fg(palette::accent())));
    frame.render_widget(paragraph, boxed);
}
