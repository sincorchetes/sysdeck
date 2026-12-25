//! The pointer on the bare screen, where no host draws it: the picture a client set, the shape
//! it named from the cursor theme, or an arrow of our own where there is no theme.

use sysdeck_compositor::backend::allocator::Fourcc;
use sysdeck_compositor::backend::renderer::element::Kind;
use sysdeck_compositor::backend::renderer::element::memory::{
    MemoryRenderBuffer, MemoryRenderBufferRenderElement,
};
use sysdeck_compositor::backend::renderer::element::surface::render_elements_from_surface_tree;

use sysdeck_compositor::input::pointer::{CursorImageStatus, CursorImageSurfaceData};
use sysdeck_compositor::output::Output;
use sysdeck_compositor::utils::{Logical, Physical, Point, Rectangle, Transform};
use sysdeck_compositor::wayland::compositor::with_states;

use super::Draws;
use super::elements::Element;
use super::theme::{Picture, Theme};
use crate::state::State;

/// `#` is the black edge, `.` the white inside and a space nothing. The tip is the hotspot.
const ARROW: [&str; 17] = [
    "#           ",
    "##          ",
    "#.#         ",
    "#..#        ",
    "#...#       ",
    "#....#      ",
    "#.....#     ",
    "#......#    ",
    "#.......#   ",
    "#........#  ",
    "#.....##### ",
    "#..#..#     ",
    "#.# #..#    ",
    "##  #..#    ",
    "#    #..#   ",
    "     #..#   ",
    "      ##    ",
];
const WIDE: usize = 12;

pub struct Cursor {
    arrow: MemoryRenderBuffer,
    theme: Theme,
}

impl Cursor {
    pub fn new() -> Self {
        let size = (WIDE as i32, ARROW.len() as i32);
        Self {
            arrow: MemoryRenderBuffer::from_slice(
                &pixels(),
                Fourcc::Abgr8888,
                size,
                1,
                Transform::Normal,
                None,
            ),
            theme: Theme::load(),
        }
    }

    pub fn has_theme(&self) -> bool {
        self.theme.is_there()
    }

    /// The pointer as it is seen on `output`: nothing if it is over another screen.
    pub fn over<R: Draws>(
        &mut self,
        renderer: &mut R,
        state: &State,
        output: &Output,
    ) -> Result<Vec<Element<R>>, R::Error> {
        let at = state.seat.get_pointer().map(|p| p.current_location());
        let at = at.unwrap_or_default();
        let corner = state.space.output_geometry(output);
        let Some(corner) = corner.filter(|_| state.output_at(at) == Some(output)) else {
            return Ok(Vec::new());
        };
        // A place on a screen less its corner: this cannot overflow.
        #[allow(clippy::arithmetic_side_effects)]
        let at = at - corner.loc.to_f64();
        let scale = output.current_scale().fractional_scale();
        self.elements(renderer, &state.cursor, at, scale)
    }

    pub fn elements<R: Draws>(
        &mut self,
        renderer: &mut R,
        image: &CursorImageStatus,
        at: Point<f64, Logical>,
        scale: f64,
    ) -> Result<Vec<Element<R>>, R::Error> {
        match image {
            CursorImageStatus::Hidden => Ok(Vec::new()),
            CursorImageStatus::Surface(surface) => {
                let hotspot = with_states(surface, |states| {
                    let data = states.data_map.get::<CursorImageSurfaceData>()?;
                    Some(data.lock().ok()?.hotspot)
                })
                .unwrap_or_default();
                // A hotspot is at most the size of a picture: this cannot overflow.
                #[allow(clippy::arithmetic_side_effects)]
                let at = at - hotspot.to_f64();
                Ok(render_elements_from_surface_tree(
                    renderer,
                    surface,
                    at.to_physical(scale).to_i32_round(),
                    scale,
                    1.0,
                    Kind::Cursor,
                ))
            }
            CursorImageStatus::Named(shape) => {
                let element = match self.theme.picture(*shape, scale) {
                    Some(picture) => themed(renderer, picture, at, scale)?,
                    None => MemoryRenderBufferRenderElement::from_buffer(
                        renderer,
                        at.to_physical(scale),
                        &self.arrow,
                        None,
                        None,
                        None,
                        Kind::Cursor,
                    )?,
                };
                Ok(vec![element.into()])
            }
        }
    }
}

/// A picture of the theme, which has the pixels of the screen: drawn one to one.
fn themed<R: Draws>(
    renderer: &mut R,
    picture: &Picture,
    at: Point<f64, Logical>,
    scale: f64,
) -> Result<MemoryRenderBufferRenderElement<R>, R::Error> {
    let (hot_x, hot_y) = picture.hotspot;
    let pointed = at.to_physical(scale);
    let corner: Point<f64, Physical> =
        (pointed.x - f64::from(hot_x), pointed.y - f64::from(hot_y)).into();
    let whole = Rectangle::from_size((f64::from(picture.width), f64::from(picture.height)).into());
    // The room it takes with no scale, so that it comes out at its own pixels.
    let room = |side: u32| (f64::from(side) / scale).round() as i32;
    MemoryRenderBufferRenderElement::from_buffer(
        renderer,
        corner,
        &picture.buffer,
        None,
        Some(whole),
        Some((room(picture.width), room(picture.height)).into()),
        Kind::Cursor,
    )
}

fn pixels() -> Vec<u8> {
    ARROW
        .iter()
        .flat_map(|row| row.bytes())
        .flat_map(|mark| match mark {
            b'#' => [0, 0, 0, 255],
            b'.' => [255, 255, 255, 255],
            _ => [0, 0, 0, 0],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrow_is_a_rectangle_of_pixels_with_its_tip_at_the_corner() {
        assert!(ARROW.iter().all(|row| row.len() == WIDE));
        let pixels = pixels();
        assert_eq!(pixels.len(), WIDE * ARROW.len() * 4);
        assert_eq!(pixels.get(..8), Some(&[0, 0, 0, 255, 0, 0, 0, 0][..]));
    }
}
