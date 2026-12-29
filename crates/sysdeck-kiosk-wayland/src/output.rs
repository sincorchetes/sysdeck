//! `wl_output`: the one screen, at its mode and at scale 1. When the screen changes, the outputs that the
//! client holds are told.

use wayland_server::protocol::wl_output::{
    self, Mode as OutputMode, Subpixel, Transform, WlOutput,
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

use super::{Mode, State};

/// What an output says of its mode: the only one there is, and the one that is preferred (both flags).
fn say_mode(output: &WlOutput, mode: Mode) {
    output.mode(
        OutputMode::all(),
        i32::try_from(mode.width).unwrap_or(i32::MAX),
        i32::try_from(mode.height).unwrap_or(i32::MAX),
        i32::try_from(mode.refresh).unwrap_or(i32::MAX),
    );
}

impl GlobalDispatch<WlOutput, ()> for State {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlOutput>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        let output = data.init(new, ());
        // The size in millimeters is not known: the card says it, and a login screen has no use for it.
        output.geometry(
            0,
            0,
            0,
            0,
            Subpixel::Unknown,
            "sysdeck".to_owned(),
            "kiosk".to_owned(),
            Transform::Normal,
        );
        say_mode(&output, state.mode);
        if output.version() >= 2 {
            output.scale(1);
        }
        if output.version() >= 4 {
            output.name("kiosk-1".to_owned());
            output.description("the screen of the login".to_owned());
        }
        if output.version() >= 2 {
            output.done();
        }
        state.outputs.push(output);
    }
}

impl Dispatch<WlOutput, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlOutput,
        _: wl_output::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        // Only `release`, which the library takes care of: an output that was let go is not alive, and
        // `announce_mode` forgets it.
    }
}

impl State {
    /// The mode changed: every output that the client holds says the new one.
    pub(crate) fn announce_mode(&mut self) {
        self.outputs.retain(Resource::is_alive);
        for output in &self.outputs {
            say_mode(output, self.mode);
            if output.version() >= 2 {
                output.done();
            }
        }
    }
}
