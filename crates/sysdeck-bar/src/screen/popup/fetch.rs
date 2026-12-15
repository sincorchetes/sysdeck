//! Asking an app for its menu, and for the submenus it fills only when they are about to show.
//! The questions go on threads of their own, so the bar never waits for an app.

use std::error::Error;
use std::thread;

use futures_lite::future::block_on;
use smithay_client_toolkit::reexports::calloop::LoopHandle;
use smithay_client_toolkit::reexports::calloop::channel::{self, Event};
use smithay_client_toolkit::reexports::client::protocol::wl_output;
use sysdeck_core::bar_indicators::Indicator;
use sysdeck_tray::{Action, Address, Entry};

use super::{Bar, Pending};
use crate::menu::{Open, Outcome};
use crate::tray;

/// What the threads that ask an app say.
pub enum Fetched {
    Menu {
        address: Address,
        path: String,
        root: Option<Entry>,
    },
    Children {
        address: Address,
        path: String,
        id: i32,
        children: Option<Vec<Entry>>,
    },
    /// What the menu of an indicator says now, and what its entries stand for.
    Indicator {
        which: Indicator,
        menu: Option<(Entry, Vec<String>)>,
    },
}

/// Takes what the threads that ask for menus say.
pub fn follow(
    events: &LoopHandle<'static, Bar>,
    fetched: channel::Channel<Fetched>,
) -> Result<(), Box<dyn Error>> {
    events.insert_source(fetched, |event, (), bar| {
        if let Event::Msg(fetched) = event {
            bar.menu_arrived(fetched);
        }
    })?;
    Ok(())
}

impl Bar {
    /// A right click on an item that has a menu: the app is asked for it, and it is shown when
    /// it answers. `anchor` is where the icon is.
    pub fn ask_menu(
        &mut self,
        address: &Address,
        path: &str,
        output: &wl_output::WlOutput,
        anchor: f32,
    ) {
        let Some(bus) = self.bus.clone() else {
            return;
        };
        self.menu.shown = None;
        self.menu.pending = Some(Pending {
            address: address.clone(),
            output: output.clone(),
            anchor,
        });
        let (tell, address, path) = (self.menu.tell.clone(), address.clone(), path.to_owned());
        thread::spawn(move || {
            let root = block_on(sysdeck_tray::fetch_menu(&bus, &address, &path));
            let _ = tell.send(Fetched::Menu {
                address,
                path,
                root,
            });
        });
    }

    /// The app is asked for what is under the entry `id` of the menu that is open.
    fn ask_children(&self, id: i32) {
        let (Some(bus), Some(shown)) = (self.bus.clone(), &self.menu.shown) else {
            return;
        };
        let tell = self.menu.tell.clone();
        let Some((address, path)) = shown
            .open
            .tray()
            .map(|(address, path)| (address.clone(), path.to_owned()))
        else {
            return;
        };
        thread::spawn(move || {
            let children = block_on(sysdeck_tray::fetch_menu_children(&bus, &address, &path, id));
            let _ = tell.send(Fetched::Children {
                address,
                path,
                id,
                children,
            });
        });
    }

    fn menu_arrived(&mut self, fetched: Fetched) {
        match fetched {
            Fetched::Menu {
                address,
                path,
                root,
            } => self.menu_read(address, path, root),
            Fetched::Children {
                address,
                path,
                id,
                children,
            } => self.children_read(&address, &path, id, children),
            Fetched::Indicator { which, menu } => self.indicator_arrived(which, menu),
        }
    }

    /// The app said its menu, or that it has none: then it is asked to show its own.
    fn menu_read(&mut self, address: Address, path: String, root: Option<Entry>) {
        let Some(pending) = self.menu.pending.take() else {
            return;
        };
        if pending.address != address {
            self.menu.pending = Some(pending);
            return;
        }
        match root.filter(|root| !root.children.is_empty()) {
            Some(root) => {
                self.show_menu(
                    &pending.output,
                    pending.anchor,
                    Open::new(address, path, root),
                );
            }
            None => self.ask_context_menu(&pending.address),
        }
    }

    /// What is under an entry arrived, if the menu it was asked for is still the one open.
    fn children_read(
        &mut self,
        address: &Address,
        path: &str,
        id: i32,
        children: Option<Vec<Entry>>,
    ) {
        let Some(shown) = self.menu.shown.as_mut() else {
            return;
        };
        if shown.open.tray() != Some((address, path)) {
            return;
        }
        let outcome = shown.open.fill(id, children.unwrap_or_default());
        self.menu_outcome(outcome);
    }

    fn ask_context_menu(&self, address: &Address) {
        if let Some(bus) = &self.bus {
            tray::ask(bus, address, Action::ContextMenu, (0, 0));
        }
    }

    pub(super) fn menu_outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Same => {}
            Outcome::Changed => self.dirty = true,
            Outcome::Close => self.close_menu(),
            Outcome::Fill(id) => {
                self.dirty = true;
                self.ask_children(id);
            }
            Outcome::Click(id) => {
                self.menu_click(id);
                self.close_menu();
            }
            Outcome::Adjust(id, step) => self.menu_adjust(id, step > 0),
        }
    }
}
