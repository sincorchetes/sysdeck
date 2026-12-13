//! What the programs draw into, counted, to be measured and not guessed: a program that hands
//! over memory it shares (`shm`) costs a copy to the card for every picture, one that hands over
//! a buffer of the card (`dmabuf`) costs none.

use smithay::backend::renderer::utils::with_renderer_surface_state;
use smithay::backend::renderer::{BufferType, buffer_type};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;

#[derive(Default)]
pub struct BufferKinds {
    shared_memory: u64,
    card: u64,
    single_pixel: u64,
    other: u64,
}

impl BufferKinds {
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
}
