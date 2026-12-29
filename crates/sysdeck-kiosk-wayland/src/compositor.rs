//! `wl_compositor`: the surfaces of the client, what it attaches to them and what it commits.
//!
//! What a surface says is kept until `commit`, as the protocol has it. Only the surface of the window
//! is shown; any other surface of the client is accepted and its buffers are let go at once.

use std::sync::Mutex;

use wayland_server::protocol::{
    wl_buffer::WlBuffer,
    wl_callback::WlCallback,
    wl_compositor::{self, WlCompositor},
    wl_region::{self, WlRegion},
    wl_surface::{self, WlSurface},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

use super::shm::BufferData;
use super::{State, xdg};
use crate::damage::Rect;

/// More damage than this is the whole of the picture, and more frame callbacks than this waiting for a
/// commit end the client: what a client makes the server hold is bounded.
const MOST_DAMAGE: usize = 64;
const MOST_CALLBACKS: usize = 64;

/// The error that ends a client that asks for more frames than may wait: the interface has none for it, so it
/// is a number of the kiosk, after those of `wl_surface` (0 to 4), and the message says it.
const TOO_MANY_FRAMES: u32 = 255;

/// What the surface was told since its last commit.
#[derive(Default)]
struct Pending {
    /// `Some(None)` is a buffer that was taken off.
    buffer: Option<Option<WlBuffer>>,
    damage: Vec<Rect>,
    /// More than `MOST_DAMAGE` rectangles: all of it.
    all: bool,
    callbacks: Vec<WlCallback>,
}

#[derive(Default)]
pub struct SurfaceData(Mutex<Pending>);

/// What a commit takes.
pub struct Committed {
    pub buffer: Option<Option<WlBuffer>>,
    /// `None` is all of the buffer.
    pub damage: Option<Vec<Rect>>,
    pub callbacks: Vec<WlCallback>,
}

impl SurfaceData {
    fn pending(&self) -> std::sync::MutexGuard<'_, Pending> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn take(&self) -> Committed {
        let mut pending = self.pending();
        let all = std::mem::take(&mut pending.all);
        let damage = std::mem::take(&mut pending.damage);
        Committed {
            buffer: pending.buffer.take(),
            damage: (!all).then_some(damage),
            callbacks: std::mem::take(&mut pending.callbacks),
        }
    }
}

/// A rectangle of the protocol, which is signed, as pixels of the picture.
fn rect(x: i32, y: i32, width: i32, height: i32) -> Option<Rect> {
    let (x, y) = (u32::try_from(x.max(0)).ok()?, u32::try_from(y.max(0)).ok()?);
    let (w, h) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    (w > 0 && h > 0).then_some(Rect { x, y, w, h })
}

impl GlobalDispatch<WlCompositor, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlCompositor>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl Dispatch<WlCompositor, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlCompositor,
        request: wl_compositor::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_compositor::Request::CreateSurface { id } => {
                data.init(id, SurfaceData::default());
            }
            wl_compositor::Request::CreateRegion { id } => {
                data.init(id, ());
            }
            _ => {}
        }
    }
}

impl Dispatch<WlRegion, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlRegion,
        _: wl_region::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        // The regions say where input goes and what is opaque: the kiosk has one window and no
        // pointer, so they change nothing.
    }
}

impl Dispatch<WlCallback, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlCallback,
        _: wayland_server::protocol::wl_callback::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<WlSurface, SurfaceData> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        surface: &WlSurface,
        request: wl_surface::Request,
        data: &SurfaceData,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_surface::Request::Attach { buffer, .. } => data.pending().buffer = Some(buffer),
            wl_surface::Request::Damage {
                x,
                y,
                width,
                height,
            }
            | wl_surface::Request::DamageBuffer {
                x,
                y,
                width,
                height,
            } => {
                let mut pending = data.pending();
                if pending.damage.len() >= MOST_DAMAGE {
                    pending.all = true;
                } else if let Some(rect) = rect(x, y, width, height) {
                    pending.damage.push(rect);
                }
            }
            wl_surface::Request::Frame { callback } => {
                let callback = init.init(callback, ());
                let mut pending = data.pending();
                if pending.callbacks.len() < MOST_CALLBACKS {
                    pending.callbacks.push(callback);
                } else {
                    drop(pending);
                    // Not answered here: `done` ends the object, and the library, finding it gone
                    // when this request returns, panics. (`docs/design/kiosk-audit.md`, F6.)
                    surface.post_error(TOO_MANY_FRAMES, "too many frames were asked for at once");
                }
            }
            wl_surface::Request::Commit => xdg::commit(state, surface, data),
            wl_surface::Request::Destroy => xdg::destroyed(state, surface),
            // The kiosk draws at scale 1, the one it says, and has no transform, opaque region or
            // input region to keep.
            _ => {}
        }
    }
}

/// Lets go of the buffer of a client that is not shown: it is free to use it again.
pub fn release(buffer: &WlBuffer) {
    if buffer.data::<BufferData>().is_some() {
        buffer.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: u32, y: u32, w: u32, h: u32) -> Option<Rect> {
        Some(Rect { x, y, w, h })
    }

    #[test]
    fn damage_is_a_rectangle_with_something_in_it_and_a_corner_that_is_not_left_of_the_picture() {
        assert_eq!(rect(3, 4, 5, 6), at(3, 4, 5, 6));
        assert_eq!(rect(0, 0, 1, 1), at(0, 0, 1, 1));
        assert_eq!(rect(-2, -7, 4, 4), at(0, 0, 4, 4));
        assert_eq!(rect(0, 0, 0, 5), None);
        assert_eq!(rect(0, 0, 5, 0), None);
        assert_eq!(rect(0, 0, -1, 5), None);
        assert_eq!(rect(0, 0, 5, -1), None);
        assert_eq!(
            rect(i32::MAX, i32::MAX, i32::MAX, i32::MAX),
            at(2_147_483_647, 2_147_483_647, 2_147_483_647, 2_147_483_647)
        );
    }
}
