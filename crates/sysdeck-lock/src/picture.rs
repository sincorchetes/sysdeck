//! The picture of the lock screen: who is locked out, a mark for each character typed and one
//! line of text.

use sysdeck_canvas::{Canvas, Color, Writer, color};
use sysdeck_look::Colors;

/// The most marks drawn: how long a long password is stays untold.
const MARKS: usize = 32;

pub struct Words<'a> {
    pub user: &'a str,
    pub typed: usize,
    pub line: &'a str,
    pub wrong: bool,
}

pub struct Painter {
    writer: Writer,
    /// Those of the profile of the user.
    colors: Colors,
}

impl Painter {
    pub fn new(colors: Colors) -> Self {
        Self {
            writer: Writer::new(),
            colors,
        }
    }

    /// Fills `pixels`, of `width` by `height`.
    pub fn paint(&mut self, pixels: &mut [u8], width: u32, height: u32, words: &Words<'_>) {
        let mut canvas = Canvas::new(pixels, width);
        canvas.fill(color(self.colors.base));
        let marks = "•".repeat(words.typed.min(MARKS));
        let text = color(self.colors.text);
        let said = color(if words.wrong {
            self.colors.bad
        } else {
            self.colors.muted
        });
        let middle = i32::try_from(height / 2).unwrap_or(0);
        let lines = [
            (words.user, 32.0, middle.saturating_sub(80), text),
            (marks.as_str(), 32.0, middle.saturating_sub(20), text),
            (words.line, 18.0, middle.saturating_add(50), said),
        ];
        for (text, size, top, color) in lines {
            self.centred(&mut canvas, text, size, top, color);
        }
    }

    fn centred(&mut self, canvas: &mut Canvas<'_>, text: &str, size: f32, top: i32, color: Color) {
        let mut line = self.writer.line(text, size);
        let left = ((canvas.width() as f32 - line.width()) / 2.0).max(0.0) as i32;
        self.writer.draw(canvas, &mut line, left, top, color);
    }
}

#[cfg(test)]
mod tests {
    use sysdeck_look::{MOCHA, Rgb};

    use super::*;

    const WIDTH: u32 = 400;
    const HEIGHT: u32 = 300;

    fn picture(painter: &mut Painter, words: &Words<'_>) -> Vec<u8> {
        let mut canvas = vec![0; (WIDTH * HEIGHT * 4) as usize];
        painter.paint(&mut canvas, WIDTH, HEIGHT, words);
        canvas
    }

    /// The left, right, top and bottom of what is not background.
    fn drawn(canvas: &[u8]) -> (u32, u32, u32, u32) {
        let Rgb(red, green, blue) = MOCHA.base;
        let background = [blue, green, red, 0xff];
        let places = canvas.as_chunks::<4>().0.iter().zip(0..);
        places
            .filter(|(pixel, _)| **pixel != background)
            .map(|(_, at)| (at % WIDTH, at / WIDTH))
            .fold((WIDTH, 0, HEIGHT, 0), |(l, r, t, b), (x, y)| {
                (l.min(x), r.max(x), t.min(y), b.max(y))
            })
    }

    #[test]
    fn the_words_are_in_the_middle_one_under_another() {
        let mut painter = Painter::new(MOCHA);
        let mut words = Words {
            user: "MMMM",
            typed: 0,
            line: "",
            wrong: false,
        };
        let (left, right, top, bottom) = drawn(&picture(&mut painter, &words));
        assert!((left + right).abs_diff(WIDTH) < 8, "{left} {right}");
        // The name starts 80 pixels over the middle and is one line of 45 high.
        assert!(top >= 79 && bottom <= 115, "{top} {bottom}");

        words.typed = 3;
        let (.., bottom) = drawn(&picture(&mut painter, &words));
        assert!((130..=175).contains(&bottom), "{bottom}");

        words.line = "MMMM";
        let (.., bottom) = drawn(&picture(&mut painter, &words));
        assert!((200..=225).contains(&bottom), "{bottom}");
    }

    #[test]
    fn a_refusal_looks_different_and_long_passwords_all_look_the_same() {
        let mut painter = Painter::new(MOCHA);
        let mut words = Words {
            user: "alice",
            typed: MARKS,
            line: "no",
            wrong: false,
        };
        let asking = picture(&mut painter, &words);
        words.typed = MARKS + 10;
        assert!(picture(&mut painter, &words) == asking);
        words.wrong = true;
        assert!(picture(&mut painter, &words) != asking);
    }
}
