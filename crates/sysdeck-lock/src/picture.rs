//! The picture of the lock screen: who is locked out, a mark for each character typed and one
//! line of text. Pixels are `ARGB8888` as `wl_shm` reads them, blue first.

use cosmic_text::{Attrs, Buffer, Color, FontSystem, Metrics, Shaping, SwashCache, Wrap};

const BACKGROUND: [u8; 3] = [0x1e, 0x1e, 0x2e];
const TEXT: Color = Color::rgb(0xcd, 0xd6, 0xf4);
const DIM: Color = Color::rgb(0x93, 0x99, 0xb2);
const WRONG: Color = Color::rgb(0xf3, 0x8b, 0xa8);
/// The most marks drawn: how long a long password is stays untold.
const MARKS: usize = 32;

pub struct Words<'a> {
    pub user: &'a str,
    pub typed: usize,
    pub line: &'a str,
    pub wrong: bool,
}

pub struct Painter {
    fonts: FontSystem,
    glyphs: SwashCache,
}

impl Painter {
    pub fn new() -> Self {
        Self {
            fonts: FontSystem::new(),
            glyphs: SwashCache::new(),
        }
    }

    /// Fills `canvas`, of `width` by `height` pixels.
    pub fn paint(&mut self, canvas: &mut [u8], width: u32, height: u32, words: &Words<'_>) {
        for pixel in canvas.as_chunks_mut::<4>().0 {
            let [red, green, blue] = BACKGROUND;
            *pixel = [blue, green, red, 0xff];
        }
        let marks = "•".repeat(words.typed.min(MARKS));
        let color = if words.wrong { WRONG } else { DIM };
        let middle = i32::try_from(height / 2).unwrap_or(0);
        let mut canvas = Canvas {
            pixels: canvas,
            width,
        };
        self.line(
            &mut canvas,
            words.user,
            32.0,
            middle.saturating_sub(80),
            TEXT,
        );
        self.line(&mut canvas, &marks, 32.0, middle.saturating_sub(20), TEXT);
        self.line(
            &mut canvas,
            words.line,
            18.0,
            middle.saturating_add(50),
            color,
        );
    }

    /// One line of text, centered, with its top at `top`.
    fn line(&mut self, canvas: &mut Canvas<'_>, text: &str, size: f32, top: i32, color: Color) {
        let metrics = Metrics::new(size, size * 1.4);
        let mut buffer = Buffer::new(&mut self.fonts, metrics);
        buffer.set_wrap(Wrap::None);
        buffer.set_size(None, Some(metrics.line_height));
        buffer.set_text(text, &Attrs::new(), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        let wide = buffer
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0, f32::max);
        let left = ((canvas.width as f32 - wide) / 2.0).max(0.0) as i32;
        buffer.draw(
            &mut self.fonts,
            &mut self.glyphs,
            color,
            |x, y, _, _, color| {
                canvas.blend(left.saturating_add(x), top.saturating_add(y), color);
            },
        );
    }
}

struct Canvas<'a> {
    pixels: &'a mut [u8],
    width: u32,
}

impl Canvas<'_> {
    /// Puts one pixel of a letter over what is there; outside the picture nothing happens.
    fn blend(&mut self, x: i32, y: i32, color: Color) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        let width = self.width as usize;
        if x >= width {
            return;
        }
        let start = y.saturating_mul(width).saturating_add(x).saturating_mul(4);
        let Some(pixel) = self.pixels.get_mut(start..start.saturating_add(3)) else {
            return;
        };
        let alpha = u16::from(color.a());
        for (under, over) in pixel.iter_mut().zip([color.b(), color.g(), color.r()]) {
            let mixed = u16::from(over) * alpha + u16::from(*under) * (255 - alpha);
            *under = u8::try_from(mixed / 255).unwrap_or(u8::MAX);
        }
    }
}

#[cfg(test)]
mod tests {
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
        let background = [0x2e, 0x1e, 0x1e, 0xff];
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
        let mut painter = Painter::new();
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
        let mut painter = Painter::new();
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

    #[test]
    fn half_a_letter_is_half_the_way() {
        let mut pixels = [100u8; 4];
        let mut canvas = Canvas {
            pixels: &mut pixels,
            width: 1,
        };
        canvas.blend(0, 0, Color::rgba(200, 200, 200, 128));
        assert_eq!(pixels, [150, 150, 150, 100]);
    }

    #[test]
    fn a_pixel_is_blended_inside_the_picture_only() {
        let mut pixels = [0u8; 16];
        let mut canvas = Canvas {
            pixels: &mut pixels,
            width: 2,
        };
        canvas.blend(1, 1, Color::rgba(200, 100, 50, 255));
        canvas.blend(0, 0, Color::rgba(255, 255, 255, 0));
        for (x, y) in [(-1, 0), (2, 0), (0, 2), (0, -1)] {
            canvas.blend(x, y, Color::rgb(9, 9, 9));
        }
        let mut expected = [0u8; 16];
        expected[12..15].copy_from_slice(&[50, 100, 200]);
        assert_eq!(pixels, expected);
    }
}
