//! The menus of the indicators: asked for on a thread of their own, shown where the icon is,
//! and what is chosen in them done on one too, so the bar never waits for a server.

use std::{thread, time::Duration};

use sysdeck_core::bar_indicators::Indicator;
use sysdeck_indicators::State;
use sysdeck_tray::Entry;
use sysdeck_wayland::reexports::wayland_client::protocol::wl_output;

use super::{Bar, Fetched, Local};
use crate::indicators;
use crate::menu::{Open, Owner, Pins};

/// What a scan of Wi-Fi networks takes to find them, in the usual case.
const SCAN_TIME: Duration = Duration::from_secs(4);

/// Reads the menu of `which` and sends it. If opening it asks for a scan and the scan was
/// started, waits `pause` for it to find networks and sends the menu once more.
fn fetch_menu(
    which: Indicator,
    read: impl Fn(Indicator) -> Option<(Entry, Pins)>,
    scan: impl FnOnce() -> bool,
    pause: Duration,
    send: impl Fn(Fetched),
) {
    send(Fetched::Indicator {
        which,
        menu: read(which),
    });
    if indicators::scans_on_open(which) && scan() {
        thread::sleep(pause);
        send(Fetched::Indicator {
            which,
            menu: read(which),
        });
    }
}

impl Bar {
    /// A click on an indicator: its menu is asked for, and shown under the icon, at `anchor` of
    /// `output`, when it arrives.
    pub fn ask_indicator_menu(
        &mut self,
        which: Indicator,
        output: &wl_output::WlOutput,
        anchor: f32,
    ) {
        self.menu.shown = None;
        self.menu.local = Some(Local {
            which,
            output: output.clone(),
            anchor,
        });
        self.tell_menu_of(which);
    }

    /// The menu of `which` is read on a thread and comes back as [`Fetched::Indicator`]. If
    /// opening it asks for a scan, the menu is read again when the scan has had time to find
    /// networks, and an open menu shows them.
    fn tell_menu_of(&self, which: Indicator) {
        let tell = self.menu.tell.clone();
        thread::spawn(move || {
            fetch_menu(
                which,
                indicators::read_menu,
                indicators::scan,
                SCAN_TIME,
                |fetched| {
                    let _ = tell.send(fetched);
                },
            );
        });
    }

    /// The menu of an indicator came: it is shown if it was asked for, or, if it is already
    /// open, its entries are read again.
    pub(super) fn indicator_arrived(&mut self, which: Indicator, menu: Option<(Entry, Pins)>) {
        let open = self
            .menu
            .shown
            .as_mut()
            .filter(|shown| shown.open.owner == Owner::Indicator(which));
        if let Some(shown) = open {
            if let Some((root, pins)) = menu {
                shown.open.refreshed(root, pins);
                self.dirty = true;
            }
            return;
        }
        let Some(local) = self.menu.local.take().filter(|local| local.which == which) else {
            return;
        };
        if let Some((root, pins)) = menu {
            let open = Open::indicator(which, root, indicators::slider(which), pins);
            self.show_menu(&local.output, local.anchor, open);
        }
    }

    /// An entry of an open menu was chosen: the app of the tray is told, or the indicator does it.
    pub(super) fn menu_click(&self, id: i32) {
        let Some(shown) = &self.menu.shown else {
            return;
        };
        match &shown.open.owner {
            Owner::Tray { address, path } => {
                if let Some(bus) = &self.bus {
                    sysdeck_tray::click_menu(bus, address, path, id);
                }
            }
            Owner::Indicator(which) => {
                let (which, pins) = (*which, shown.open.pins.clone());
                thread::spawn(move || {
                    indicators::click(which, id, &pins);
                });
            }
        }
    }

    /// The slider of an open menu was moved; the menu is read again when it was.
    pub(super) fn menu_adjust(&self, id: i32, up: bool) {
        let Some(Owner::Indicator(which)) = self.menu.shown.as_ref().map(|s| s.open.owner.clone())
        else {
            return;
        };
        let tell = self.menu.tell.clone();
        thread::spawn(move || {
            if indicators::adjust(which, id, up) {
                let menu = indicators::read_menu(which);
                let _ = tell.send(Fetched::Indicator { which, menu });
            }
        });
    }

    /// The middle click on an indicator does its quick action, without a menu.
    pub fn quick_action(&self, state: State) {
        thread::spawn(move || {
            indicators::quick(state);
        });
    }
}

#[cfg(test)]
mod tests;
