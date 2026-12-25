//! Telling programs how large to draw (`fractional-scale`), so that on a screen with a scale
//! they are sharp and not stretched. Those without it learn the whole number of the screens
//! their surfaces enter.

use sysdeck_compositor::output::Output;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::wayland::compositor::{SurfaceData, with_states};
use sysdeck_compositor::wayland::fractional_scale::{
    FractionalScaleHandler, with_fractional_scale,
};

use crate::state::State;

/// Says to one surface the scale of the screen it is seen on. Only a change is sent.
pub fn tell_scale(states: &SurfaceData, output: &Output) {
    with_fractional_scale(states, |told| {
        told.set_preferred_scale(output.current_scale().fractional_scale());
    });
}

impl FractionalScaleHandler for State {
    /// Before it is seen anywhere: the screen with the keyboard is where it will likely be.
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        if let Some(output) = self.current_output() {
            with_states(&surface, |states| tell_scale(states, output));
        }
    }
}
