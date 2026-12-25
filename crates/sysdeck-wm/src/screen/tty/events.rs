//! What the kernel and the session say: a frame was shown, a key was pressed, the console
//! changed.

use std::error::Error;

use sysdeck_compositor::backend::drm::{DrmDeviceNotifier, DrmEvent, DrmNode};
use sysdeck_compositor::backend::input::InputEvent;
use sysdeck_compositor::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use sysdeck_compositor::backend::session::libseat::{LibSeatSession, LibSeatSessionNotifier};
use sysdeck_compositor::backend::session::{Event as SessionEvent, Session};
use sysdeck_compositor::backend::udev::{UdevBackend, UdevEvent};
use sysdeck_compositor::reexports::calloop::LoopHandle;
use sysdeck_compositor::reexports::input::Libinput;

use super::cards::Cards;
use crate::app::App;

/// What a card says: a frame was shown on one of its monitors, and its monitors came or went.
/// `index` is the place of the card among those that are driven.
pub fn listen_card(
    events: &LoopHandle<'static, App>,
    session: &LibSeatSession,
    index: usize,
    node: DrmNode,
    drm: DrmDeviceNotifier,
) -> Result<(), Box<dyn Error>> {
    events.insert_source(drm, move |event, metadata, app| match event {
        DrmEvent::VBlank(crtc) => {
            let when = metadata.take();
            app.on_card(index, |card, state| card.shown(crtc, when, state));
        }
        DrmEvent::Error(error) => eprintln!("sysdeck-wm: the graphics card: {error}"),
    })?;

    // A monitor plugged or unplugged is a change of the card.
    let udev = UdevBackend::new(session.seat())?;
    events.insert_source(udev, move |event, _, app| {
        if let UdevEvent::Changed { device_id } = event
            && device_id == node.dev_id()
        {
            app.on_tty(|cards, state| cards.set_up_card_again(index, state));
        }
    })?;
    Ok(())
}

/// The keyboard, the pointer and the console, which are one for all the cards.
pub fn listen_session(
    events: &LoopHandle<'static, App>,
    session: &LibSeatSession,
    seat: LibSeatSessionNotifier,
) -> Result<Libinput, Box<dyn Error>> {
    let mut libinput = Libinput::new_with_udev(LibinputSessionInterface::from(session.clone()));
    libinput
        .udev_assign_seat(&session.seat())
        .map_err(|()| "libinput could not take the seat")?;
    let input = LibinputInputBackend::new(libinput.clone());
    events.insert_source(input, |event, _, app| {
        match &event {
            InputEvent::DeviceAdded { device } => {
                app.state.touchpads.add(device.clone());
                app.state.pointer_added(device.clone());
                app.state.panels.add(device);
            }
            InputEvent::DeviceRemoved { device } => {
                app.state.touchpads.remove(device);
                app.state.pointer_removed(device);
                app.state.panels.remove(device);
            }
            _ => {}
        }
        app.state.input(event);
    })?;

    events.insert_source(seat, |event, _, app| match event {
        SessionEvent::PauseSession => app.on_tty(|cards, _| cards.pause()),
        SessionEvent::ActivateSession => app.on_tty(Cards::resume),
    })?;
    Ok(libinput)
}
