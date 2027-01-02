//! When a picture is seen. `presentation-time` tells a program the moment each of its frames
//! reached the screen, which video players use to keep picture and sound together. `fifo` holds
//! a program's next picture until the one before had its turn, which games use not to run ahead.

use std::collections::HashMap;
use std::time::Duration;

use sysdeck_compositor::backend::drm::{DrmEventMetadata, DrmEventTime};
use sysdeck_compositor::desktop::layer_map_for_output;
use sysdeck_compositor::desktop::utils::{
    OutputPresentationFeedback, take_presentation_feedback_surface_tree, with_surfaces_surface_tree,
};
use sysdeck_compositor::output::Output;
use sysdeck_compositor::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind;
use sysdeck_compositor::reexports::wayland_server::backend::ClientId;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::reexports::wayland_server::{Client, DisplayHandle, Resource};
use sysdeck_compositor::utils::{Clock, Monotonic, Time};
use sysdeck_compositor::wayland::compositor::{CompositorHandler, SurfaceData};
use sysdeck_compositor::wayland::fifo::FifoBarrierCachedState;
use sysdeck_compositor::wayland::presentation::{PresentationState, Refresh};

use sysdeck_wm_tree::WindowId;

use crate::commit_timing::{next_frame, release_due};
use crate::monitors::id_of;
use crate::state::State;

pub mod drawn;

/// Tells the programs of a frame when it reached the monitor, by the clock of the card if it
/// says.
pub fn seen(
    mut feedback: OutputPresentationFeedback,
    output: &Output,
    when: Option<DrmEventMetadata>,
) {
    let refresh = output.current_mode().and_then(|mode| lasts(mode.refresh));
    let refresh = refresh.map_or(Refresh::Unknown, Refresh::fixed);
    let card = when.as_ref().and_then(|metadata| match metadata.time {
        DrmEventTime::Monotonic(time) => Some(time).filter(|time| !time.is_zero()),
        DrmEventTime::Realtime(_) => None,
    });
    let sequence = when.map_or(0, |metadata| u64::from(metadata.sequence));
    let (time, flags) = match card {
        Some(time) => (
            Time::<Monotonic>::from(time),
            Kind::Vsync | Kind::HwClock | Kind::HwCompletion,
        ),
        None => (Clock::<Monotonic>::new().now(), Kind::Vsync),
    };
    feedback.presented(time, refresh, sequence, flags);
}

/// How long a frame lasts at a refresh in thousandths of a hertz.
pub(crate) fn lasts(millihertz: i32) -> Option<Duration> {
    let millihertz = u64::try_from(millihertz).ok()?;
    1_000_000_000_000_u64
        .checked_div(millihertz)
        .map(Duration::from_nanos)
}

impl State {
    /// Only where there is a monitor to say when: not while nested.
    pub fn offer_presentation(&mut self) {
        // The global lives as long as the compositor.
        let clock = Clock::<Monotonic>::new().id() as u32;
        PresentationState::new::<Self>(&self.display, clock);
        self.offer_commit_timing();
    }

    /// Who is to be told when the frame about to be shown on a screen is seen.
    pub fn feedback_for(&self, output: &Output) -> OutputPresentationFeedback {
        let mut feedback = OutputPresentationFeedback::new(output);
        let on = |_: &WlSurface, _: &SurfaceData| Some(output.clone());
        let no_flags = |_: &WlSurface, _: &SurfaceData| Kind::empty();
        if self.lock.is_locked() {
            if let Some(surface) = id_of(output).and_then(|id| self.lock.surface_on(id)) {
                take_presentation_feedback_surface_tree(surface, &mut feedback, on, no_flags);
            }
            return feedback;
        }
        for placed in self.scene_of(output).windows {
            if let Some(window) = self.windows.get(&placed.window) {
                window.take_presentation_feedback(&mut feedback, on, no_flags);
            }
        }
        for layer in layer_map_for_output(output).layers() {
            layer.take_presentation_feedback(&mut feedback, on, no_flags);
        }
        feedback
    }

    /// A screen was drawn and nothing had changed on it: it shows what was last handed to it,
    /// which so had its turn. A picture held behind that one by `fifo` goes on now; left for
    /// when the frames are next asked for (16 ms later), it would miss the refresh it was made
    /// for. The frames themselves are still asked for later.
    pub fn nothing_new_on(&mut self, output: &Output) {
        self.pace.unchanged_draw();
        self.release_fifo_where(output, Turn::Drawn);
    }

    /// A screen was drawn with something new on it and handed to be shown: what its surfaces
    /// hold had its turn.
    pub fn screen_drawn(&mut self, output: &Output) {
        self.capture.screen_drawn();
        self.pace.drawn();
        self.each_surface_on(output, |_, states| drawn::drawn(states));
    }

    /// A frame went on a screen: its refresh came, so a picture held behind it by `fifo` goes on,
    /// as the protocol means. A draw is not enough: drawn late, a screen is drawn once a refresh,
    /// and a program that commits twice for each picture (Mesa's Vulkan) got one in two. Only
    /// behind a picture that was drawn, or the next takes its place unseen.
    pub fn refreshed(&mut self, output: &Output) {
        self.release_fifo_where(output, Turn::Drawn);
    }

    /// A frame of a screen had its turn: what waited for it may go on. Windows that are not
    /// seen anywhere are let go too, or their programs would stop where they are.
    pub fn release_fifo(&mut self, output: &Output) {
        self.release_fifo_where(output, Turn::Any);
    }

    fn release_fifo_where(&mut self, output: &Output, turn: Turn) {
        let mut waiting: HashMap<ClientId, Client> = HashMap::new();
        let next = next_frame(output);
        let mut pending = false;
        self.each_surface_on(output, |surface, states| {
            if turn == Turn::Any || !drawn::yet_to_be_drawn(states) {
                release_barrier(surface, states, &mut waiting);
            }
            pending |= release_due(surface, states, next, &mut waiting);
        });
        self.clear_blockers(waiting);
        // A commit that waits for its time makes no damage, so nothing would ask again.
        if pending {
            self.needs_redraw = true;
        }
    }

    /// A window that is being resized with the pointer is not held to the pace of the screen:
    /// its program may answer each size as soon as it has it. A program that presents with
    /// `fifo` (wgpu does, and `rio`) would otherwise answer once for each refresh, and the
    /// window would follow the pointer late.
    pub fn release_fifo_of(&mut self, id: WindowId) {
        let Some(window) = self.windows.get(&id) else {
            return;
        };
        let mut waiting: HashMap<ClientId, Client> = HashMap::new();
        window.with_surfaces(|surface, states| release_barrier(surface, states, &mut waiting));
        self.clear_blockers(waiting);
    }

    /// The surfaces of the windows on `output` (and of those seen on no screen), of its layers
    /// and of its lock.
    fn each_surface_on(&self, output: &Output, mut each: impl FnMut(&WlSurface, &SurfaceData)) {
        for (id, window) in &self.windows {
            let seen_on = self.desktop.output_of(*id);
            if seen_on.is_none() || seen_on == id_of(output) {
                window.with_surfaces(&mut each);
            }
        }
        // The map is let go before the commits are taken, which look at it again.
        for layer in layer_map_for_output(output).layers() {
            layer.with_surfaces(&mut each);
        }
        if let Some(surface) = id_of(output).and_then(|id| self.lock.surface_on(id)) {
            with_surfaces_surface_tree(surface, &mut each);
        }
    }

    fn clear_blockers(&mut self, waiting: HashMap<ClientId, Client>) {
        let display = self.display.clone();
        for client in waiting.into_values() {
            self.client_compositor_state(&client)
                .blocker_cleared(self, &display);
        }
    }
}

/// Run before each commit of a surface, so that a frame is asked for whatever becomes of it.
///
/// A commit that waits for its time (`commit-timing`) or for its turn (`fifo`) is held and
/// makes no damage, and what holds it is let go only when a frame goes out ([`State::release_fifo`]).
/// The EGL of NVIDIA names the next refresh as the time of each picture, right after the frame
/// before was shown: with no frame on the way, nothing would draw again, and the program would
/// wait for a picture that nobody asked for until a key or the pointer made the screen change.
/// A frame that is asked for for a held commit shows nothing new, and lets it go.
pub fn ask_for_a_frame(state: &mut State, _: &DisplayHandle, _: &WlSurface) {
    state.needs_redraw = true;
}

/// Which barriers a screen lets go: all, or only behind pictures it was drawn with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Turn {
    Any,
    Drawn,
}

/// Lets the next commit of a surface through, and notes whose it is.
fn release_barrier(
    surface: &WlSurface,
    states: &SurfaceData,
    waiting: &mut HashMap<ClientId, Client>,
) {
    let mut cached = states.cached_state.get::<FifoBarrierCachedState>();
    if let Some(barrier) = cached.current().barrier.take() {
        barrier.signal();
        if let Some(client) = surface.client() {
            waiting.insert(client.id(), client);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_lasts_the_inverse_of_the_refresh() {
        assert_eq!(lasts(50_000), Some(Duration::from_millis(20)));
        assert_eq!(lasts(60_000), Some(Duration::from_nanos(16_666_666)));
        assert_eq!(lasts(0), None);
        assert_eq!(lasts(-1), None);
    }
}

#[cfg(test)]
mod held_tests;

#[cfg(test)]
mod fifo_tests;
