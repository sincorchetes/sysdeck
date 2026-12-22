//! The indicators of the bar (see `docs/design/bar-indicators.md`): which of them are loaded,
//! as the user chose in Settings, and what they say now. One that is turned off is not loaded.

use std::error::Error;

use smithay_client_toolkit::reexports::calloop::LoopHandle;
use smithay_client_toolkit::reexports::calloop::channel::{Channel, Event, Sender};
use sysdeck_core::bar_indicators::{BarIndicators, Indicator};
use sysdeck_core::config::Store;
use sysdeck_indicators::{
    BACKUPS, BLUEZ, Bank, CLIPBOARD, COMPOSITOR, ETHERNET, Icon, KEYRING, MPRIS, Make,
    NETWORK_MANAGER, PIPEWIRE, POWER_DAEMON, PRINTING, Power, Server, Source, State, VPN, Watcher,
};

use crate::screen::Bar;

mod bluetooth_menu;
mod clipboard_menu;
mod entries;
mod ethernet_menu;
mod keyring_menu;
mod menus;
mod player_menu;
mod profile_menu;
mod record_menu;
mod sound_menu;
mod vpn_menu;
mod wifi_menu;
mod window;
mod words;

pub use menus::{adjust, click, quick, read as read_menu, scan, scans_on_open, slider};
pub use player_menu::open_best as open_player;
pub use window::{open_backups, open_clipboard_search, open_power, open_printing_jobs};
pub use words::words;

pub struct Indicators {
    bank: Bank,
    chosen: Option<BarIndicators>,
    shown: Vec<State>,
}

/// What the user chose, from the configuration: everything on the right if nothing is chosen,
/// or if the file cannot be read.
pub fn chosen() -> BarIndicators {
    Store::of_user().map_or_else(BarIndicators::default, |store| {
        store.load().config.bar_indicators
    })
}

impl Indicators {
    /// `changed` is told, from a thread of a source, that what is shown may have changed.
    pub fn new(changed: Sender<()>) -> Self {
        let make = move |indicator| -> Option<Box<dyn Source>> {
            let server: Server = match indicator {
                Indicator::Power => return Some(Box::new(Power)),
                Indicator::Sound => PIPEWIRE,
                Indicator::Wifi => NETWORK_MANAGER,
                Indicator::Ethernet => ETHERNET,
                Indicator::Vpn => VPN,
                Indicator::Bluetooth => BLUEZ,
                Indicator::Record => COMPOSITOR,
                Indicator::Player => MPRIS,
                Indicator::Profile => POWER_DAEMON,
                Indicator::Keyring => KEYRING,
                Indicator::Clipboard => CLIPBOARD,
                Indicator::Printing => PRINTING,
                Indicator::Backups => BACKUPS,
            };
            let changed = changed.clone();
            Some(Box::new(Watcher::start(indicator, server, move || {
                let _ = changed.send(());
            })))
        };
        Self::with(Box::new(make))
    }

    fn with(make: Make) -> Self {
        Self {
            bank: Bank::new(make),
            chosen: None,
            shown: Vec::new(),
        }
    }

    /// Loads what is on and drops what is off, as `choice` says. Says whether the choice
    /// is another one.
    pub fn choose(&mut self, choice: BarIndicators) -> bool {
        let other = self.chosen.as_ref() != Some(&choice);
        if other {
            self.bank.follow(&choice);
            self.chosen = Some(choice);
            self.refresh();
        }
        other
    }

    pub fn refresh(&mut self) {
        self.shown = self.bank.read();
    }

    /// What the indicator drawn `nth` among the indicators shows.
    pub fn nth(&self, nth: usize) -> Option<State> {
        self.shown.get(nth).copied()
    }

    /// Where the indicator is among the ones drawn, and what it shows.
    pub fn find(&self, indicator: Indicator) -> Option<(usize, State)> {
        let at = self
            .shown
            .iter()
            .position(|state| state.indicator() == indicator)?;
        Some((at, self.shown[at]))
    }

    pub fn icons(&self) -> Vec<Icon> {
        self.shown.iter().map(|state| state.icon()).collect()
    }

    pub fn place(&self) -> sysdeck_core::bar_tray::TrayPosition {
        self.chosen
            .as_ref()
            .map(BarIndicators::place)
            .unwrap_or_default()
    }
}

/// Redraws when a source says that what it shows may have changed.
pub fn follow(
    events: &LoopHandle<'static, Bar>,
    changed: Channel<()>,
) -> Result<(), Box<dyn Error>> {
    events.insert_source(changed, |event, _, bar| {
        if let Event::Msg(()) = event {
            bar.indicators.refresh();
            bar.changed();
        }
    })?;
    Ok(())
}

/// The user chose these: loads and drops what changed, and redraws if anything did.
pub fn apply(bar: &mut Bar, choice: BarIndicators) {
    if bar.indicators.choose(choice) {
        bar.painter.indicators_position = bar.indicators.place();
        bar.changed();
    }
}

#[cfg(test)]
mod tests;
