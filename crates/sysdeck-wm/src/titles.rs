//! The title bars: the text a client gave, drawn into pictures that are kept while they are the
//! same.

use std::collections::HashMap;

use cosmic_text::{Attrs, Buffer, Color, FontSystem, Metrics, Shaping, SwashCache, Wrap};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::utils::Transform;
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::XdgToplevelSurfaceData;
use sysdeck_look::Colors;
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
        let background = key.look.background(key.colors);
        let (width, height) = (key.pixels(key.width), key.pixels(key.height));
        let margin = key.pixels(paint::MARGIN);
        let mut canvas = paint::Canvas::new(width, height, margin, background);
        let size = 13.0 * f32::from(key.percent) / 100.0;
        let mut text = Buffer::new(&mut self.fonts, Metrics::new(size, height as f32));
        text.set_wrap(Wrap::None);
        text.set_size(Some(canvas.text_width() as f32), Some(height as f32));
        text.set_text(&key.text, &Attrs::new(), Shaping::Advanced, None);
        text.shape_until_scroll(&mut self.fonts, false);
        let [red, green, blue] = key.look.foreground(key.colors);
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

    #[test]
    fn a_title_is_one_bounded_line() {
        assert_eq!(clean("a\nb\u{1b}[31mc\0"), "ab[31mc");
        assert_eq!(clean(&"ñ".repeat(1000)).chars().count(), LONGEST);
    }
}
