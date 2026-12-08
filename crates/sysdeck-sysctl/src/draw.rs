//! Drawing of the Kernel panel: the profiles, or the settings of the open one.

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
    job::Profile,
    machine::Machine,
    panel::{Modal, SysctlPanel},
};

pub fn draw(panel: &SysctlPanel, frame: &mut Frame, area: Rect) {
    let [head, body, foot] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(0),
        Constraint::Length(2),
    ])
    .areas(area);
    let (title, lines, cursor) = content(panel);
    let heading = Style::new()
        .fg(palette::accent())
        .add_modifier(Modifier::BOLD);
    frame.render_widget(Paragraph::new(title).style(heading), head);
    draw_list(frame, body, lines, cursor);
    let note = Paragraph::new(panel.note.clone().unwrap_or_default()).wrap(Wrap { trim: true });
    frame.render_widget(note.style(Style::new().fg(palette::muted())), foot);
    match &panel.modal {
        Some(Modal::Line(_, form)) => form.draw(frame, area),
        Some(Modal::Confirm(question, _)) => draw_question(frame, area, question),
        None => {}
    }
}

fn content(panel: &SysctlPanel) -> (String, Vec<Line<'static>>, usize) {
    let Some(data) = &panel.data else {
        return (t!("loading").into_owned(), vec![], 0);
    };
    match (panel.open, panel.selected()) {
        (Some(row), Some(profile)) => (
            t!("profile", name = profile.name).into_owned(),
            settings(profile, &data.machine),
            row,
        ),
        _ => {
            let applied = match &data.machine.applied {
                Some(name) => t!("applied_now", name = name),
                None => t!("none_applied"),
            };
            let lines = data.profiles.iter().map(profile_line).collect();
            (applied.into_owned(), lines, panel.cursor)
        }
    }
}

fn profile_line(profile: &Profile) -> Line<'static> {
    let about = if profile.builtin {
        t!(format!("about.{}", profile.name))
    } else {
        t!("own")
    };
    Line::from(format!("{:<20} {about}", profile.name))
}

/// Each setting with what the machine has now, marking what differs and what a later file wins.
fn settings(profile: &Profile, machine: &Machine) -> Vec<Line<'static>> {
    profile
        .settings
        .iter()
        .map(|(key, value)| {
            let now = machine.values.get(key);
            let state = match now {
                Some(now) if now == value => String::new(),
                Some(now) => t!("now", value = now).into_owned(),
                None => t!("absent").into_owned(),
            };
            let mut text = format!("{key} = {value}  {state}");
            let style = match machine.overridden.get(key) {
                Some(file) => {
                    text = format!("{text}  {}", t!("overridden", file = file));
                    Style::new().fg(palette::warn())
                }
                None if state.is_empty() => Style::new().fg(palette::muted()),
                None => Style::new(),
            };
            Line::from(text).style(style)
        })
        .collect()
}

/// The list with the line under the cursor highlighted and kept in view.
fn draw_list(frame: &mut Frame, area: Rect, mut lines: Vec<Line<'static>>, cursor: usize) {
    if let Some(line) = lines.get_mut(cursor) {
        *line = line
            .clone()
            .patch_style(Style::new().add_modifier(Modifier::REVERSED));
    }
    let height = usize::from(area.height);
    let offset = cursor.saturating_sub(height.saturating_sub(1));
    let visible: Vec<_> = lines.into_iter().skip(offset).take(height).collect();
    frame.render_widget(Paragraph::new(visible), area);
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
