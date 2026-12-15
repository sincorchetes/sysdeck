//! What the kernel and the session say: a frame was shown, a key was pressed, the console
//! changed.

use std::error::Error;

use smithay::backend::drm::{DrmDeviceNotifier, DrmEvent, DrmNode};
use smithay::backend::input::InputEvent;
use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use smithay::backend::session::libseat::{LibSeatSession, LibSeatSessionNotifier};
use smithay::backend::session::{Event as SessionEvent, Session};
use smithay::backend::udev::{UdevBackend, UdevEvent};
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::input::Libinput;

use super::Tty;
use crate::app::App;

pub fn listen(
    events: &LoopHandle<'static, App>,
    session: &LibSeatSession,
    card: DrmNode,
    drm: DrmDeviceNotifier,
    seat: LibSeatSessionNotifier,
) -> Result<Libinput, Box<dyn Error>> {
    events.insert_source(drm, |event, metadata, app| match event {
        DrmEvent::VBlank(crtc) => {
            let when = metadata.take();
            app.on_tty(|screen, state| screen.shown(crtc, when, state));
        }
        DrmEvent::Error(error) => eprintln!("sysdeck-wm: the graphics card: {error}"),
    })?;

    // A monitor plugged or unplugged is a change of the card.
    let udev = UdevBackend::new(session.seat())?;
    events.insert_source(udev, move |event, _, app| {
        if let UdevEvent::Changed { device_id } = event
            && device_id == card.dev_id()
        {
            app.on_tty(Tty::set_up_again);
        }
    })?;

    let mut libinput = Libinput::new_with_udev(LibinputSessionInterface::from(session.clone()));
    libinput
        .udev_assign_seat(&session.seat())
        .map_err(|()| "libinput could not take the seat")?;
    let input = LibinputInputBackend::new(libinput.clone());
    events.insert_source(input, |event, _, app| {
        match &event {
            InputEvent::DeviceAdded { device } => {
                app.state.touchpads.add(device.clone());
                app.state.panels.add(device);
            }
            InputEvent::DeviceRemoved { device } => {
                app.state.touchpads.remove(device);
                app.state.panels.remove(device);
            }
            _ => {}
        }
        app.state.input(event);
    })?;

    events.insert_source(seat, |event, _, app| match event {
        SessionEvent::PauseSession => app.on_tty(|screen, _| screen.pause()),
        SessionEvent::ActivateSession => app.on_tty(Tty::resume),
    })?;
    Ok(libinput)
}
