//! The title bars: the text a client gave, drawn into pictures that are kept while they are the
//! same.

use std::collections::HashMap;

use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Wrap};
use sysdeck_compositor::backend::allocator::Fourcc;
use sysdeck_compositor::backend::renderer::element::memory::MemoryRenderBuffer;
use sysdeck_compositor::utils::Transform;
use sysdeck_compositor::wayland::compositor::with_states;
use sysdeck_compositor::wayland::shell::xdg::XdgToplevelSurfaceData;
use sysdeck_look::{Colors, Rgb};
use sysdeck_wm_tree::{Title, WindowId};

use crate::state::State;

mod paint;

/// The most characters of a title that are drawn.
const LONGEST: usize = 256;

/// Everything a picture depends on.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    text: String,
    width: u32,
    height: u32,
    look: paint::Look,
    colors: Colors,
    /// The scale of the screen it is on, as a percentage: drawn at its pixels, it is sharp.
    percent: u16,
}

impl Key {
    /// A length of the screen in the pixels of the picture.
    fn pixels(&self, length: u32) -> u32 {
        length.saturating_mul(u32::from(self.percent)).div_ceil(100)
    }
}

pub struct Titles {
    fonts: FontSystem,
    glyphs: SwashCache,
    drawn: HashMap<Key, MemoryRenderBuffer>,
}

impl Titles {
    pub fn new() -> Self {
        Self {
            fonts: FontSystem::new(),
            glyphs: SwashCache::new(),
            drawn: HashMap::new(),
        }
    }

    /// Each title bar with its picture. Pictures not asked for are forgotten.
    pub fn draw(
        &mut self,
        titles: &[(Title, u16)],
        state: &State,
    ) -> Vec<(Title, MemoryRenderBuffer)> {
        let mut kept = HashMap::new();
        let mut pictures = Vec::new();
        for (title, percent) in titles {
            let key = Key {
                text: clean(&state.title_of(title.window)),
                width: title.area.width,
                height: title.area.height,
                look: paint::Look::of(title),
                colors: state.colors,
                percent: *percent,
            };
            if key.width == 0 || key.height == 0 {
                continue;
            }
            let picture = kept.entry(key.clone()).or_insert_with(|| {
                self.drawn
                    .remove(&key)
                    .unwrap_or_else(|| self.picture(&key))
            });
            pictures.push((*title, picture.clone()));
        }
        self.drawn = kept;
        pictures
    }

    fn picture(&mut self, key: &Key) -> MemoryRenderBuffer {
        let Rgb(red, green, blue) = key.colors.base;
        let (width, height) = (key.pixels(key.width), key.pixels(key.height));
        let margin = key.pixels(paint::MARGIN);
        let mut canvas = paint::Canvas::new(width, height, margin, [red, green, blue]);
        let size = 13.0 * f32::from(key.percent) / 100.0;
        let mut text = Buffer::new(&mut self.fonts, Metrics::new(size, height as f32));
        text.set_wrap(Wrap::None);
        text.set_size(Some(canvas.text_width() as f32), Some(height as f32));
        let font = Attrs::new().family(Family::Monospace);
        text.set_text(&key.text, &font, Shaping::Advanced, None);
        text.shape_until_scroll(&mut self.fonts, false);
        let ink = key.look.ink(key.colors);
        let widest = text.layout_runs().map(|run| run.line_w).fold(0.0, f32::max);
        frame(&mut canvas, key, widest, ink, [red, green, blue]);
        let [red, green, blue] = ink;
        text.draw(
            &mut self.fonts,
            &mut self.glyphs,
            Color::rgb(red, green, blue),
            |x, y, width, height, color| canvas.blend(x, y, width, height, color.as_rgba()),
        );
        let size = (
            i32::try_from(width).unwrap_or(i32::MAX),
            i32::try_from(height).unwrap_or(i32::MAX),
        );
        MemoryRenderBuffer::from_slice(
            canvas.pixels(),
            Fourcc::Abgr8888,
            size,
            1,
            Transform::Normal,
            None,
        )
    }
}

/// The line along the top and the sides that come down from it, with the line left open where
/// the name sits.
fn frame(canvas: &mut paint::Canvas, key: &Key, widest: f32, ink: [u8; 3], base: [u8; 3]) {
    let (width, height) = (key.pixels(key.width), key.pixels(key.height));
    let (thick, head) = (key.pixels(paint::LINE), key.pixels(paint::HEAD));
    let below = height.saturating_sub(head);
    canvas.rectangle(0, head, width, thick, ink);
    canvas.rectangle(0, head, thick, below, ink);
    canvas.rectangle(width.saturating_sub(thick), head, thick, below, ink);
    if widest > 0.0 {
        let (margin, gap) = (key.pixels(paint::MARGIN), key.pixels(paint::GAP));
        // A conversion from a float saturates.
        let named = (widest.ceil() as u32).min(canvas.text_width());
        let open = named.saturating_add(gap.saturating_mul(2));
        canvas.rectangle(margin.saturating_sub(gap), head, open, thick, base);
    }
}

impl State {
    /// The title a client gave its window, as it came.
    fn title_of(&self, window: WindowId) -> String {
        let surface = self
            .windows
            .get(&window)
            .and_then(|window| window.toplevel())
            .map(|top| top.wl_surface());
        surface
            .and_then(|surface| {
                with_states(surface, |states| {
                    let data = states.data_map.get::<XdgToplevelSurfaceData>()?;
                    data.lock().ok()?.title.clone()
                })
            })
            .unwrap_or_default()
    }
}

/// A title is what a client says: one line, no control characters, and not without end.
fn clean(title: &str) -> String {
    title
        .chars()
        .filter(|c| !c.is_control())
        .take(LONGEST)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(widest: f32, percent: u16) -> (paint::Canvas, u32, u32) {
        let key = Key {
            text: String::new(),
            width: 100,
            height: 22,
            look: paint::Look::Focused,
            colors: sysdeck_look::MOCHA,
            percent,
        };
        let (width, height) = (key.pixels(100), key.pixels(22));
        let mut canvas = paint::Canvas::new(width, height, key.pixels(paint::MARGIN), [0, 0, 0]);
        frame(&mut canvas, &key, widest, [9, 9, 9], [0, 0, 0]);
        (canvas, width, height)
    }

    /// Whether the pixel at a place is the ink.
    fn inked(canvas: &paint::Canvas, width: u32, x: u32, y: u32) -> bool {
        let row = (y as usize).saturating_mul(width as usize);
        let at = row.saturating_add(x as usize).saturating_mul(4);
        canvas.pixels().get(at) == Some(&9)
    }

    #[test]
    fn the_line_runs_along_the_top_with_the_sides_coming_down_and_a_gap_for_the_name() {
        let (canvas, width, height) = drawn(30.0, 100);
        let at = |x, y| inked(&canvas, width, x, y);
        // The top line, and what is over it, which is nothing.
        assert!(at(50, 9) && at(50, 10) && !at(50, 8) && !at(50, 11));
        // The sides, from the line to the bottom, and nothing between them.
        assert!(at(0, 9) && at(1, 21) && at(width - 1, 21) && at(width - 2, 9));
        assert!(!at(2, 15) && !at(width - 3, 15));
        assert_eq!(height, 22);
        // Open where the name sits: from 4 pixels before it to 4 after.
        assert!(!at(8, 9) && !at(12, 10) && !at(45, 9));
        assert!(at(7, 9) && at(47, 9));
    }

    #[test]
    fn with_no_name_there_is_no_gap_and_with_a_scale_everything_grows() {
        let (canvas, width, _) = drawn(0.0, 100);
        assert!((0..width).all(|x| inked(&canvas, width, x, 9)));
        let (canvas, width, height) = drawn(30.0, 200);
        assert_eq!((width, height), (200, 44));
        // The line is twice as far down and twice as thick.
        assert!(inked(&canvas, width, 100, 18) && inked(&canvas, width, 100, 21));
        assert!(!inked(&canvas, width, 100, 17) && !inked(&canvas, width, 100, 22));
    }

    #[test]
    fn a_title_is_one_bounded_line() {
        assert_eq!(clean("a\nb\u{1b}[31mc\0"), "ab[31mc");
        assert_eq!(clean(&"ñ".repeat(1000)).chars().count(), LONGEST);
    }
}
