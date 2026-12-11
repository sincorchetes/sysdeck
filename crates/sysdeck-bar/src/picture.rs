//! The picture of the bar, and where a click lands on it.

use sysdeck_canvas::{Canvas, Color, Writer};

pub const HEIGHT: u32 = 24;
/// The width of the button of a workspace.
const BUTTON: u32 = 28;
const SIZE: f32 = 13.0;
/// From the top of the bar to the top of a line of that size.
const TOP: i32 = 3;
const MARGIN: f32 = 10.0;

const BACKGROUND: Color = Color::rgb(0x18, 0x18, 0x25);
const TEXT: Color = Color::rgb(0xcd, 0xd6, 0xf4);
const ACTIVE: Color = Color::rgb(0x89, 0xb4, 0xfa);
const ON_ACTIVE: Color = Color::rgb(0x11, 0x11, 0x1b);

pub struct Button<'a> {
    pub name: &'a str,
    pub active: bool,
}

/// Which button is at `x`.
pub fn button_at(x: f64, buttons: usize) -> Option<usize> {
    if x < 0.0 {
        return None;
    }
    // A conversion from a float saturates.
    let at = (x / f64::from(BUTTON)) as usize;
    (at < buttons).then_some(at)
}

#[derive(Default)]
pub struct Painter {
    writer: Writer,
}

impl Painter {
    /// Fills `pixels`, `width` by [`HEIGHT`].
    pub fn paint(&mut self, pixels: &mut [u8], width: u32, buttons: &[Button<'_>], words: &str) {
        let mut canvas = Canvas::new(pixels, width);
        canvas.fill(BACKGROUND);
        let lefts = (0..).map(|at: u32| at.saturating_mul(BUTTON));
        for (button, left) in buttons.iter().zip(lefts) {
            self.button(&mut canvas, button, i32::try_from(left).unwrap_or(i32::MAX));
        }
        let mut line = self.writer.line(words, SIZE);
        let left = (width as f32 - line.width() - MARGIN).max(0.0) as i32;
        self.writer.draw(&mut canvas, &mut line, left, TOP, TEXT);
    }

    fn button(&mut self, canvas: &mut Canvas<'_>, button: &Button<'_>, left: i32) {
        let side = i32::try_from(BUTTON).unwrap_or(0);
        let mut color = TEXT;
        if button.active {
            let height = i32::try_from(HEIGHT).unwrap_or(0);
            canvas.rectangle(left, 0, side, height, ACTIVE);
            color = ON_ACTIVE;
        }
        let mut line = self.writer.line(button.name, SIZE);
        let inside = ((BUTTON as f32 - line.width()) / 2.0).max(0.0) as i32;
        self.writer
            .draw(canvas, &mut line, left.saturating_add(inside), TOP, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: u32 = 300;

    fn picture(buttons: &[Button<'_>], words: &str) -> Vec<u8> {
        let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
        Painter::default().paint(&mut pixels, WIDTH, buttons, words);
        pixels
    }

    /// The columns where something is not the background.
    fn columns(pixels: &[u8]) -> Vec<u32> {
        let background = [0x25, 0x18, 0x18, 0xff];
        let mut found: Vec<u32> = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(0..)
            .filter(|(pixel, _)| **pixel != background)
            .map(|(_, at)| at % WIDTH)
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    #[test]
    fn a_click_lands_on_the_button_under_it() {
        assert_eq!(button_at(0.0, 3), Some(0));
        assert_eq!(button_at(27.9, 3), Some(0));
        assert_eq!(button_at(28.0, 3), Some(1));
        assert_eq!(button_at(83.0, 3), Some(2));
        assert_eq!(button_at(84.0, 3), None);
        assert_eq!(button_at(-1.0, 3), None);
        assert_eq!(button_at(5.0, 0), None);
    }

    #[test]
    fn the_active_workspace_is_filled_in_its_place() {
        let buttons = [
            Button {
                name: "1",
                active: false,
            },
            Button {
                name: "2",
                active: true,
            },
        ];
        let found = columns(&picture(&buttons, ""));
        // The whole of the second, and only the figure of the first.
        assert!((28..56).all(|x| found.contains(&x)), "{found:?}");
        assert!(!found.contains(&1) && !found.contains(&60), "{found:?}");
    }

    #[test]
    fn the_name_is_in_the_middle_of_its_button() {
        let button = |name| Button {
            name,
            active: false,
        };
        let found = columns(&picture(&[button(""), button("8")], ""));
        let (first, last) = (found.first().unwrap(), found.last().unwrap());
        // The second button goes from 28 to 56.
        assert!((first + last).abs_diff(83) <= 3, "{found:?}");
    }

    #[test]
    fn the_words_end_at_the_right() {
        let found = columns(&picture(&[], "12:00"));
        let (first, last) = (found.first().copied(), found.last().copied());
        assert!(first.is_some_and(|x| x > 200), "{found:?}");
        assert!(last.is_some_and(|x| (270..=291).contains(&x)), "{found:?}");
    }
}
