//! The items of the tray (`sysdeck-tray`): the apps that keep an icon in the bar. They are
//! followed on a thread of their own, so the bar never waits for an app.

use futures_lite::future::block_on;
use smithay_client_toolkit::reexports::calloop::channel::Sender;
use sysdeck_tray::{Action, Address, Event, Item, Status};
use zbus::Connection;

/// The items, in the order they came.
#[derive(Default)]
pub struct Tray {
    items: Vec<Item>,
}

impl Tray {
    /// Takes what an item did. True if what is shown may have changed.
    pub fn apply(&mut self, event: Event) -> bool {
        match event {
            Event::Added(item) | Event::Changed(item) => {
                match self.items.iter_mut().find(|i| i.address == item.address) {
                    Some(known) => *known = item,
                    None => self.items.push(item),
                }
            }
            Event::Removed(address) => self.items.retain(|i| i.address != address),
        }
        true
    }

    /// Those worth showing: an app that says it is passive keeps out of the way.
    pub fn shown(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.status != Status::Passive)
    }

    pub fn at(&self, at: usize) -> Option<&Item> {
        self.shown().nth(at)
    }
}

/// What the tooltip of an item says: what it says itself, else its title, else its name.
/// `None` if there is nothing to say.
pub fn tip_words(item: &Item) -> Option<(String, String)> {
    let (title, text) = match &item.tooltip {
        Some(tip) => (tip.title.clone(), tip.text.clone()),
        None => (item.title.clone(), String::new()),
    };
    let title = if title.is_empty() && text.is_empty() {
        item.id.clone()
    } else {
        title
    };
    (!title.is_empty() || !text.is_empty()).then_some((title, text))
}

/// What a button of the pointer asks of an item.
pub fn action_of(button: u32) -> Option<Action> {
    use smithay_client_toolkit::seat::pointer::{BTN_LEFT, BTN_MIDDLE, BTN_RIGHT};
    match button {
        BTN_LEFT => Some(Action::Activate),
        BTN_MIDDLE => Some(Action::SecondaryActivate),
        BTN_RIGHT => Some(Action::ContextMenu),
        _ => None,
    }
}

/// Opens the bus of the session and sends what the items do. Without a bus there is no tray:
/// the bar goes on without one.
pub fn follow(tell: Sender<Event>) -> Option<Connection> {
    let bus = match block_on(Connection::session()) {
        Ok(bus) => bus,
        Err(error) => {
            eprintln!("sysdeck-bar: no tray: {error}");
            return None;
        }
    };
    sysdeck_tray::follow(bus.clone(), move |event| tell.send(event).is_ok());
    Some(bus)
}

/// Asks the app of `address` for what a click means.
pub fn ask(bus: &Connection, address: &Address, action: Action, at: (i32, i32)) {
    sysdeck_tray::ask(bus, address, action, at.0, at.1);
}

#[cfg(test)]
mod tests;
