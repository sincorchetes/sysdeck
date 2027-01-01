//! What the programs draw into, counted, to be measured and not guessed: a program that hands
//! over memory it shares (`shm`) costs a copy to the card for every picture, one that hands over
//! a buffer of the card (`dmabuf`) costs none.

use sysdeck_compositor::backend::allocator::Buffer;
use sysdeck_compositor::backend::renderer::utils::with_renderer_surface_state;
use sysdeck_compositor::backend::renderer::{BufferType, buffer_type};
use sysdeck_compositor::reexports::wayland_server::Resource;
use sysdeck_compositor::reexports::wayland_server::backend::ObjectId;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::wayland::dmabuf::get_dmabuf;

#[derive(Default)]
pub struct BufferKinds {
    shared_memory: u64,
    card: u64,
    single_pixel: u64,
    other: u64,
    /// The pictures of the window that has the keyboard, and the last buffer it gave: how a
    /// game in a window fares is told by how often it draws and by what.
    focused_commits: u64,
    last_focused: Option<String>,
}

/// What a buffer is, in words: shared memory, or a buffer of the card with its format and
/// modifier (what decides whether a plane can show it with no drawing).
fn describe(surface: &WlSurface) -> Option<String> {
    with_renderer_surface_state(surface, |state| {
        let buffer = state.buffer()?;
        Some(match get_dmabuf(buffer) {
            Ok(dmabuf) => format!("dmabuf {:?}", dmabuf.format()),
            Err(_) => format!("{:?}", buffer_type(buffer)),
        })
    })
    .flatten()
}

/// The buffer the surface shows now, to tell one the program made again from one it reuses.
pub fn buffer_id(surface: &WlSurface) -> Option<ObjectId> {
    with_renderer_surface_state(surface, |state| state.buffer().map(|buffer| buffer.id())).flatten()
}

impl BufferKinds {
    /// The window that has the keyboard committed (`surface` is its own).
    pub fn count_focused(&mut self, surface: &WlSurface) {
        self.focused_commits = self.focused_commits.saturating_add(1);
        if let Some(buffer) = describe(surface) {
            self.last_focused = Some(buffer);
        }
    }

    /// How often the window with the keyboard drew in `millis`, and by what.
    pub fn focused_summary(&self, millis: u64) -> String {
        let tenths = self
            .focused_commits
            .saturating_mul(10_000)
            .checked_div(millis.max(1))
            .unwrap_or(0);
        format!(
            "focused window: commits {} = {}.{} per s, last buffer {}",
            self.focused_commits,
            tenths / 10,
            tenths % 10,
            self.last_focused.as_deref().unwrap_or("none")
        )
    }

    /// A surface was committed: counts the buffer it now has, if any.
    pub fn count(&mut self, surface: &WlSurface) {
        let kind = with_renderer_surface_state(surface, |state| {
            state.buffer().map(|buffer| buffer_type(buffer))
        })
        .flatten();
        let Some(kind) = kind else { return };
        let counter = match kind {
            Some(BufferType::Shm) => &mut self.shared_memory,
            Some(BufferType::Dma) => &mut self.card,
            Some(BufferType::SinglePixel) => &mut self.single_pixel,
            _ => &mut self.other,
        };
        *counter = counter.saturating_add(1);
    }

    pub fn summary(&self) -> String {
        format!(
            "commits shm {} dmabuf {} single_pixel {} other {}",
            self.shared_memory, self.card, self.single_pixel, self.other
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_counted_until_a_program_commits() {
        assert_eq!(
            BufferKinds::default().summary(),
            "commits shm 0 dmabuf 0 single_pixel 0 other 0"
        );
    }

    #[test]
    fn the_rate_of_the_window_with_the_keyboard_is_said_in_tenths_a_second() {
        let kinds = BufferKinds {
            focused_commits: 3010,
            last_focused: Some("dmabuf Format".to_owned()),
            ..BufferKinds::default()
        };
        assert_eq!(
            kinds.focused_summary(60_000),
            "focused window: commits 3010 = 50.1 per s, last buffer dmabuf Format"
        );
        assert_eq!(
            BufferKinds::default().focused_summary(0),
            "focused window: commits 0 = 0.0 per s, last buffer none"
        );
    }
}
