//! What goes under a box drawn over a panel.

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    widgets::{Clear, Widget},
};

use crate::palette;

/// Wipes an area and paints it with the profile's colors. [`Clear`] alone leaves the colors of
/// the terminal, so a box over a dark panel came out white on a light one.
pub struct Backdrop;

impl Widget for Backdrop {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        Clear.render(area, buffer);
        buffer.set_style(area, Style::new().bg(palette::base()).fg(palette::text()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_there_goes_and_the_colors_are_those_of_the_profile() {
        let area = Rect::new(0, 0, 3, 1);
        let mut buffer = Buffer::empty(area);
        buffer.set_string(0, 0, "abc", Style::new());
        Backdrop.render(area, &mut buffer);
        let cell = &buffer[(1, 0)];
        assert_eq!(cell.symbol(), " ");
        assert_eq!((cell.bg, cell.fg), (palette::base(), palette::text()));
    }
}
