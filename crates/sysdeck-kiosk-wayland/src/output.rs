//! `wl_output`: the one screen, at its mode and at scale 1.

use wayland_server::protocol::wl_output::{
    self, Mode as OutputMode, Subpixel, Transform, WlOutput,
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

use super::State;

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
        let mode = state.mode;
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
        output.mode(
            // The only mode there is, and the one that is preferred: both flags of a mode.
            OutputMode::all(),
            i32::try_from(mode.width).unwrap_or(i32::MAX),
            i32::try_from(mode.height).unwrap_or(i32::MAX),
            i32::try_from(mode.refresh).unwrap_or(i32::MAX),
        );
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
        // Only `release`, which the library takes care of.
    }
}
