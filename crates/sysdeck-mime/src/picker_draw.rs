//! The box of the picker, over the middle of the panel.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Borders, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::{Backdrop, palette};

use crate::{
    picker::Picker,
    text::{MOST, clean, fit},
    work::Op,
};

const WIDTH: u16 = 64;

pub fn draw(picker: &Picker, frame: &mut Frame, area: Rect) {
    let wanted = u16::try_from(picker.choices.len()).unwrap_or(u16::MAX);
    let width = WIDTH.min(area.width);
    let height = wanted.saturating_add(2).min(area.height);
    let rect = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    frame.render_widget(Backdrop, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(palette::accent()))
        .title(format!(" {} ", title(picker)));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let rows = usize::from(inner.height);
    let first = (picker.cursor + 1).saturating_sub(rows);
    let lines: Vec<Line<'static>> = picker
        .choices
        .iter()
        .enumerate()
        .skip(first)
        .take(rows)
        .map(|(place, choice)| {
            let text = fit(&choice.name, usize::from(inner.width).saturating_sub(2));
            let style = if place == picker.cursor {
                Style::new()
                    .bg(palette::surface())
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::new()
            };
            Line::styled(format!(" {text}"), style)
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

fn title(picker: &Picker) -> String {
    let mime = clean(&picker.mime, MOST);
    match picker.op {
        Op::SetDefault | Op::UnsetDefault => t!("pick_default", mime = mime),
        Op::Add => t!("pick_add", mime = mime),
        Op::Remove => t!("pick_remove", mime = mime),
    }
    .into_owned()
}

#[cfg(test)]
mod tests;
