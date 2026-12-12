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

/// What the right of the bar says.
#[derive(Debug, Clone, Copy, Default)]
pub struct Said<'a> {
    /// The battery, the day and the time.
    pub words: &'a str,
    /// What is playing.
    pub song: Option<&'a str>,
    /// That the screen is being seen.
    pub notice: Option<&'a str>,
}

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

    /// Fills a canvas as high as [`HEIGHT`]. The notice that the screen is seen goes before the
    /// words, and what is playing before that, where there is room for it.
    pub fn paint(&mut self, canvas: &mut Canvas<'_>, buttons: &[Button<'_>], said: Said<'_>) {
        let width = canvas.width();
        canvas.fill(color(self.colors.base));
        let lefts = (0..).map(|at: u32| at.saturating_mul(BUTTON));
        for (button, left) in buttons.iter().zip(lefts) {
            self.button(canvas, button, i32::try_from(left).unwrap_or(i32::MAX));
        }
        let mut line = self.writer.line(said.words, SIZE);
        let left = (width as f32 - line.width() - MARGIN).max(0.0) as i32;
        let text = color(self.colors.text);
        self.writer.draw(canvas, &mut line, left, TOP, text);
        let mut before = left as f32;
        if let Some(notice) = said.notice {
            before = self.notice(canvas, buttons.len(), before, notice);
        }
        if let Some(song) = said.song {
            self.song(canvas, buttons.len(), before, song);
        }
    }

    /// Right before the words, in the color of what is wrong so that it is not missed. It is
    /// not left out for lack of room: it is cut, but it stays. Returns where it starts.
    fn notice(&mut self, canvas: &mut Canvas<'_>, buttons: usize, words: f32, text: &str) -> f32 {
        let start = buttons as f32 * BUTTON as f32 + MARGIN;
        let room = (words - GAP - start).max(LEAST);
        let mut line = self.writer.paragraph(text, SIZE, room, 1, true);
        let left = (words - GAP - line.width()).max(start);
        self.writer
            .draw(canvas, &mut line, left as i32, TOP, color(self.colors.bad));
        left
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
        let said = Said {
            words,
            song,
            notice: None,
        };
        Painter::new(MOCHA).paint(&mut canvas, buttons, said);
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
        let mut canvas = Canvas::new(&mut pixels, WIDTH);
        Painter::new(LATTE).paint(&mut canvas, &buttons, Said::default());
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

    /// The columns of a picture with a notice where something is of the color of what is wrong.
    fn red_columns(buttons: &[Button<'_>], said: Said<'_>) -> Vec<u32> {
        let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
        let mut canvas = Canvas::new(&mut pixels, WIDTH);
        Painter::new(MOCHA).paint(&mut canvas, buttons, said);
        let Rgb(red, green, blue) = MOCHA.bad;
        let mut found: Vec<u32> = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(0..)
            .filter(|(pixel, _)| **pixel == [blue, green, red, 0xff])
            .map(|(_, at)| at % WIDTH)
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    fn noticed<'a>(words: &'a str, song: Option<&'a str>) -> Said<'a> {
        Said {
            words,
            song,
            notice: Some("● Screen seen"),
        }
    }

    #[test]
    fn the_notice_is_in_the_color_of_what_is_wrong_and_only_when_there_is_one() {
        let alone = Said {
            words: "12:00",
            ..Said::default()
        };
        assert!(red_columns(&[], alone).is_empty());
        assert!(!red_columns(&[], noticed("12:00", None)).is_empty());
    }

    #[test]
    fn the_notice_is_before_the_words_with_a_gap_and_never_over_the_buttons() {
        let button = |name| Button {
            name,
            active: false,
        };
        let buttons = [button("1"), button("2")];
        let words_start = columns(&picture(&buttons, "12:00"))
            .into_iter()
            .find(|x| *x > 100)
            .unwrap();
        let found = red_columns(&buttons, noticed("12:00", None));
        let (first, last) = (found.first().unwrap(), found.last().unwrap());
        assert!(*first >= 56, "{found:?}");
        assert!(
            (20..=30).contains(&(words_start - last)),
            "{last} {words_start}"
        );
    }

    #[test]
    fn what_is_playing_moves_before_the_notice_and_the_notice_stays_when_there_is_no_room() {
        let buttons = [Button {
            name: "1",
            active: false,
        }];
        let with_song = red_columns(&buttons, noticed("12:00", Some("♪ Song")));
        let without = red_columns(&buttons, noticed("12:00", None));
        // The notice does not move for a song.
        assert_eq!(with_song, without);
        // With the words of a machine with a battery there is little room, and it is still there.
        let crowded = red_columns(&buttons, noticed("Battery 87%    Fri 12   12:00", None));
        assert!(!crowded.is_empty());
        assert!(crowded.iter().all(|x| *x >= 28), "{crowded:?}");
    }

    #[test]
    fn the_words_end_at_the_right() {
        let found = columns(&picture(&[], "12:00"));
        let (first, last) = (found.first().copied(), found.last().copied());
        assert!(first.is_some_and(|x| x > 200), "{found:?}");
        assert!(last.is_some_and(|x| (270..=291).contains(&x)), "{found:?}");
    }
}
