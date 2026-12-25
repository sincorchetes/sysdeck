//! Matching what is driven to what is plugged in and wanted: monitors that came or were turned
//! on are driven, those that left or were turned off are let go, and the others take the mode
//! asked for.

use std::error::Error;
use std::time::Duration;

use sysdeck_compositor::output::Mode as OutputMode;
use sysdeck_compositor::reexports::calloop::timer::{TimeoutAction, Timer};
use sysdeck_compositor::reexports::drm::control::{Device, Mode, ResourceHandles, connector, crtc};

use super::super::cursor::Cursor;
use super::super::{Painter, Shows, dmabuf};
use super::Tty;
use super::connectors::{Anchor, Plugged, plugged};
use super::described::{described, set_rotation, set_scale};
use super::hdr::state::Event as HdrEvent;
use super::monitor::{Monitor, all_shown};
use crate::state::State;

/// How long a monitor that left is still known to clients that are about to ask for it.
mod driving;

const FORGOTTEN_AFTER: Duration = Duration::from_secs(5);

impl Tty {
    /// Looks again at what is plugged in. `seen_elsewhere`: another card has a monitor that is
    /// driven, so this one is not made to drive one that was not wanted just to have something
    /// to show. `anchor` is what the first card's first monitor gives the mirrors; what this
    /// card's own first gives is returned if this is the first card, for the others.
    pub fn scan(
        &mut self,
        state: &mut State,
        seen_elsewhere: bool,
        anchor: Option<Anchor>,
    ) -> Option<Anchor> {
        let (plugged, own) =
            match plugged(self.outputs.device(), &state.wishes, &self.prefix, anchor) {
                Ok(found) => found,
                Err(error) => {
                    eprintln!("sysdeck-wm: could not look for monitors: {error}");
                    return None;
                }
            };
        self.let_go_of_the_others(state, &plugged);
        self.change_modes(state, &plugged);
        for new in plugged.iter().filter(|new| new.on) {
            self.drive_if_not(state, new);
        }
        // Better one that was not wanted than none to see.
        let nothing = self.monitors.is_empty() && !seen_elsewhere;
        if let (true, Some(first)) = (nothing, plugged.first()) {
            self.drive_if_not(state, first);
        }
        self.rescale(&plugged);
        self.offer_leases(state);
        self.seen = plugged
            .iter()
            .map(|p| {
                let driven = self.monitor_at(p.info.handle());
                p.entry(driven.map(|monitor| monitor.mode))
            })
            .collect();
        self.tint(state);
        own.filter(|_| self.index == 0)
    }

    fn monitor_at(&self, connector: connector::Handle) -> Option<&Monitor> {
        self.monitors.iter().find(|m| m.connector == connector)
    }

    fn let_go_of_the_others(&mut self, state: &mut State, plugged: &[Plugged]) {
        let wanted = |monitor: &Monitor| {
            plugged
                .iter()
                .any(|p| p.info.handle() == monitor.connector && p.on)
        };
        let (kept, gone): (Vec<_>, Vec<_>) = self.monitors.drain(..).partition(wanted);
        self.monitors = kept;
        for mut monitor in gone {
            monitor.leave_hdr();
            // Turned off and not unplugged: the user asked, and is followed.
            let turned_off = plugged.iter().any(|p| p.info.handle() == monitor.connector);
            if turned_off {
                state.turn_off_screen(&monitor.output);
            } else {
                state.remove_screen(&monitor.output);
            }
            self.withdraw(state, monitor);
        }
    }

    fn change_modes(&mut self, state: &mut State, plugged: &[Plugged]) {
        let changes: Vec<_> = self
            .monitors
            .iter()
            .enumerate()
            .filter_map(|(index, monitor)| {
                let found = plugged
                    .iter()
                    .find(|p| p.info.handle() == monitor.connector);
                let mode = found.map(|p| p.mode).filter(|mode| *mode != monitor.mode)?;
                Some((index, mode))
            })
            .collect();
        if changes.is_empty() {
            return;
        }
        let done = on_renderer!(self, renderer => {
            let screens = (&mut self.painter, &mut self.cursor);
            Ok(use_modes(&mut self.monitors, screens, renderer, state, changes))
        });
        match done {
            // A monitor in HDR was tried again with its new mode: what the screens show may have changed.
            Ok(true) => state.refresh_color_support(),
            Ok(false) => {}
            Err(error) => eprintln!("sysdeck-wm: no renderer to change the modes: {error}"),
        }
    }

    fn rescale(&self, plugged: &[Plugged]) {
        for monitor in &self.monitors {
            let found = plugged
                .iter()
                .find(|p| p.info.handle() == monitor.connector);
            if let Some(wanted) = found {
                set_scale(&monitor.output, wanted.scale);
                set_rotation(&monitor.output, wanted.wish.rotation);
            }
        }
    }

    fn drive_if_not(&mut self, state: &mut State, new: &Plugged) {
        if self.monitor_at(new.info.handle()).is_none()
            && let Err(error) = self.drive(state, new)
        {
            eprintln!("sysdeck-wm: {} was left off: {error}", new.name);
        }
    }
}

/// Gives each monitor its mode, drawing with `renderer`. `screens` is what the card draws with.
fn use_modes<R: Shows>(
    monitors: &mut [Monitor],
    (painter, cursor): (&mut Painter, &mut Cursor),
    renderer: &mut R,
    state: &State,
    changes: Vec<(usize, Mode)>,
) -> bool {
    let mut hdr_tried = false;
    for (index, mode) in changes {
        // If the card cannot take the mode at the bandwidth it has, the manager draws the other
        // monitors again without their overlay planes: it is given what they show.
        let shown = all_shown(monitors, renderer, painter, cursor, state);
        let Some(monitor) = monitors.get_mut(index) else {
            continue;
        };
        if let Err(error) = monitor.scanout.use_mode(mode, renderer, &shown) {
            eprintln!("sysdeck-wm: a monitor kept its mode: {error}");
            continue;
        }
        monitor.mode = mode;
        // What the card was told of HDR was tested for the mode before: it is tested again.
        if monitor.hdr_wanted.is_some() {
            monitor.settle_hdr(HdrEvent::ModeChanged);
            hdr_tried = true;
        }
        let mode = OutputMode::from(mode);
        monitor
            .output
            .change_current_state(Some(mode), None, None, None);
        monitor.output.set_preferred(mode);
    }
    hdr_tried
}
