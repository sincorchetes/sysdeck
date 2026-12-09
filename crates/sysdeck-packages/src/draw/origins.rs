//! The box where the list is narrowed to one repository.

use ratatui::{Frame, layout::Rect, style::Style, text::Line, widgets::Block};
use rust_i18n::t;
use sysdeck_panel::{Backdrop, palette};

use crate::panel::Picker;

const WIDTH: u16 = 60;

/// A repository as it is written: some packages do not say theirs.
pub(super) fn label(name: &str) -> String {
    if name.is_empty() {
        t!("origin_unknown").into_owned()
    } else {
        name.to_owned()
    }
}

pub(super) fn draw(picker: &mut Picker, frame: &mut Frame, area: Rect) {
    let all = std::iter::once(t!("origin_all").into_owned());
    let each = picker
        .origins
        .iter()
        .map(|(name, count)| format!("{} ({count})", label(name)));
    let lines: Vec<Line> = all
        .chain(each)
        .enumerate()
        .map(|(at, text)| row(text, at == picker.selected))
        .collect();

    let width = WIDTH.min(area.width);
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
        .title(format!(" {} ", t!("origin_title")))
        .title_bottom(format!(" {} ", t!("origin_hint")))
        .border_style(Style::new().fg(palette::accent()));
    let inner = block.inner(rect);
    frame.render_widget(Backdrop, rect);
    frame.render_widget(block, rect);
    picker
        .scroll
        .reveal(picker.selected, usize::from(inner.height));
    let count = lines.len();
    picker.scroll.show(frame, inner, lines);
    sysdeck_panel::click::list(inner, picker.scroll.offset(), count, picker.selected);
}

fn row(text: String, selected: bool) -> Line<'static> {
    let line = Line::styled(text, Style::new().fg(palette::text()));
    if selected {
        line.style(Style::new().fg(palette::accent()).bg(palette::surface()))
    } else {
        line
    }
}
