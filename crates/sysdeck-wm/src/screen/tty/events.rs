//! What the kernel and the session say: a frame was shown, a key was pressed, the console
//! changed.

use std::error::Error;

use smithay::backend::drm::{DrmDeviceNotifier, DrmEvent};
use smithay::backend::input::InputEvent;
use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use smithay::backend::session::libseat::{LibSeatSession, LibSeatSessionNotifier};
use smithay::backend::session::{Event as SessionEvent, Session};
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::input::{Device, Libinput};

use super::Tty;
use crate::app::App;

pub fn listen(
    events: &LoopHandle<'static, App>,
    session: &LibSeatSession,
    drm: DrmDeviceNotifier,
    seat: LibSeatSessionNotifier,
) -> Result<Libinput, Box<dyn Error>> {
    events.insert_source(drm, |event, _, app| match event {
        DrmEvent::VBlank(_) => app.on_tty(Tty::shown),
        DrmEvent::Error(error) => eprintln!("sysdeck-wm: the graphics card: {error}"),
    })?;

    let mut libinput = Libinput::new_with_udev(LibinputSessionInterface::from(session.clone()));
    libinput
        .udev_assign_seat(&session.seat())
        .map_err(|()| "libinput could not take the seat")?;
    let input = LibinputInputBackend::new(libinput.clone());
    events.insert_source(input, |event, _, app| {
        if let InputEvent::DeviceAdded { device } = &event {
            enable_tapping(device.clone());
        }
        app.state.input(event);
    })?;

    events.insert_source(seat, |event, _, app| match event {
        SessionEvent::PauseSession => app.on_tty(|screen, _| screen.pause()),
        SessionEvent::ActivateSession => app.on_tty(Tty::resume),
    })?;
    Ok(libinput)
}

/// A touch of the touchpad is a click.
fn enable_tapping(mut touchpad: Device) {
    if touchpad.config_tap_finger_count() > 0
        && let Err(error) = touchpad.config_tap_set_enabled(true)
    {
        eprintln!("sysdeck-wm: tapping could not be turned on: {error:?}");
    }
}
