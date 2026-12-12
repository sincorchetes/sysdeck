//! The picture of the bar, and where a click lands on it.

use sysdeck_canvas::{Canvas, Writer, color};
use sysdeck_look::Colors;

pub const HEIGHT: u32 = 24;
/// The width of the button of a workspace.
const BUTTON: u32 = 28;
const SIZE: f32 = 13.0;
/// From the top of the bar to the top of a line of that size.
const TOP: i32 = 3;
const MARGIN: f32 = 10.0;
/// Between what is playing and the words on the right.
const GAP: f32 = 24.0;
/// Less room than this and what is playing is not shown.
const LEAST: f32 = 60.0;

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

pub struct Painter {
    writer: Writer,
    /// Those of the profile of the user.
    pub colors: Colors,
}

impl Painter {
    pub fn new(colors: Colors) -> Self {
        Self {
            writer: Writer::new(),
            colors,
        }
    }

    /// Fills a canvas as high as [`HEIGHT`]. What is playing goes between the buttons and the
    /// words, where there is room for it.
    pub fn paint(
        &mut self,
        canvas: &mut Canvas<'_>,
        buttons: &[Button<'_>],
        words: &str,
        song: Option<&str>,
    ) {
        let width = canvas.width();
        canvas.fill(color(self.colors.base));
        let lefts = (0..).map(|at: u32| at.saturating_mul(BUTTON));
        for (button, left) in buttons.iter().zip(lefts) {
            self.button(canvas, button, i32::try_from(left).unwrap_or(i32::MAX));
        }
        let mut line = self.writer.line(words, SIZE);
        let left = (width as f32 - line.width() - MARGIN).max(0.0) as i32;
        let text = color(self.colors.text);
        self.writer.draw(canvas, &mut line, left, TOP, text);
        if let Some(song) = song {
            self.song(canvas, buttons.len(), left as f32, song);
        }
    }

    /// Right before the words, cut where it would reach the buttons.
    fn song(&mut self, canvas: &mut Canvas<'_>, buttons: usize, words: f32, song: &str) {
        let start = buttons as f32 * BUTTON as f32 + MARGIN;
        let end = words - GAP;
        let room = end - start;
        if room < LEAST {
            return;
        }
        let mut line = self.writer.paragraph(song, SIZE, room, 1, false);
        let left = (end - line.width()).max(start) as i32;
        let ink = color(self.colors.muted);
        self.writer.draw(canvas, &mut line, left, TOP, ink);
    }

    fn button(&mut self, canvas: &mut Canvas<'_>, button: &Button<'_>, left: i32) {
        let side = i32::try_from(BUTTON).unwrap_or(0);
        let mut ink = color(self.colors.text);
        if button.active {
            let height = i32::try_from(HEIGHT).unwrap_or(0);
            canvas.rectangle(left, 0, side, height, color(self.colors.accent));
            ink = color(self.colors.base);
        }
        let mut line = self.writer.line(button.name, SIZE);
        let inside = ((BUTTON as f32 - line.width()) / 2.0).max(0.0) as i32;
        self.writer
            .draw(canvas, &mut line, left.saturating_add(inside), TOP, ink);
    }
}

#[cfg(test)]
mod tests {
    use sysdeck_look::{LATTE, MOCHA, Rgb};

    use super::*;

    const WIDTH: u32 = 300;

    fn picture(buttons: &[Button<'_>], words: &str) -> Vec<u8> {
        with_song(buttons, words, None)
    }

    fn with_song(buttons: &[Button<'_>], words: &str, song: Option<&str>) -> Vec<u8> {
        let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
        let mut canvas = Canvas::new(&mut pixels, WIDTH);
        Painter::new(MOCHA).paint(&mut canvas, buttons, words, song);
        pixels
    }

    /// The columns where something is not the background.
    fn columns(pixels: &[u8]) -> Vec<u32> {
        let Rgb(red, green, blue) = MOCHA.base;
        let background = [blue, green, red, 0xff];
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
    fn the_bar_wears_the_colors_of_the_profile() {
        let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
        let buttons = [Button {
            name: "1",
            active: true,
        }];
        Painter::new(LATTE).paint(&mut Canvas::new(&mut pixels, WIDTH), &buttons, "", None);
        let at = |x: usize| pixels[x * 4..x * 4 + 3].to_vec();
        let bytes = |Rgb(red, green, blue): Rgb| vec![blue, green, red];
        assert_eq!(at(1), bytes(LATTE.accent));
        assert_eq!(at(200), bytes(LATTE.base));
    }

    #[test]
    fn what_is_playing_goes_before_the_words_and_never_over_them_or_the_buttons() {
        let button = |name| Button {
            name,
            active: false,
        };
        let buttons = [button("1"), button("2")];
        let alone = columns(&picture(&buttons, "12:00"));
        let words_start = alone.iter().copied().find(|x| *x > 100).unwrap();
        let long = "♪ A very long title indeed — Some Band";
        for song in ["♪ Song", long] {
            let both = columns(&with_song(&buttons, "12:00", Some(song)));
            let added: Vec<u32> = both.into_iter().filter(|x| !alone.contains(x)).collect();
            let (first, last) = (added.first().unwrap(), added.last().unwrap());
            // After the buttons, and a gap before the words.
            assert!(*first >= 56, "{added:?}");
            assert!(*last + 20 <= words_start, "{last} {words_start}");
        }
        // A short one is right against the words, with the gap between.
        let short = columns(&with_song(&buttons, "12:00", Some("♪ Song")));
        let last = short
            .into_iter()
            .filter(|x| !alone.contains(x))
            .max()
            .unwrap();
        assert!(
            (20..=30).contains(&(words_start - last)),
            "{last} {words_start}"
        );
        // With no room it is left out.
        let crowded = "Battery 87%    Fri 12   12:00";
        let narrow = columns(&with_song(&buttons, crowded, Some("♪ Song")));
        let words_only = columns(&picture(&buttons, crowded));
        assert_eq!(narrow, words_only);
    }

    #[test]
    fn the_words_end_at_the_right() {
        let found = columns(&picture(&[], "12:00"));
        let (first, last) = (found.first().copied(), found.last().copied());
        assert!(first.is_some_and(|x| x > 200), "{found:?}");
        assert!(last.is_some_and(|x| (270..=291).contains(&x)), "{found:?}");
    }
}
