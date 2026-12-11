//! The pointer on the bare screen, where no host draws it: the picture a client set, or an
//! arrow of our own.

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::memory::{
    MemoryRenderBuffer, MemoryRenderBufferRenderElement,
};
use smithay::backend::renderer::element::surface::render_elements_from_surface_tree;
use smithay::backend::renderer::gles::{GlesError, GlesRenderer};
use smithay::input::pointer::{CursorImageStatus, CursorImageSurfaceData};
use smithay::utils::{Logical, Point, Transform};
use smithay::wayland::compositor::with_states;

use super::elements::Element;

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
        }
    }

    pub fn elements(
        &self,
        renderer: &mut GlesRenderer,
        image: &CursorImageStatus,
        at: Point<f64, Logical>,
        scale: f64,
    ) -> Result<Vec<Element>, GlesError> {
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
            // Shapes by name are not offered: whatever is named is the arrow.
            CursorImageStatus::Named(_) => {
                let arrow = MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    at.to_physical(scale),
                    &self.arrow,
                    None,
                    None,
                    None,
                    Kind::Cursor,
                )?;
                Ok(vec![arrow.into()])
            }
        }
    }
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
