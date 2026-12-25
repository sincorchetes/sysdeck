//! The windows of the compositor, as it lists them to the programs that may see the screen
//! (`ext-foreign-toplevel-list`): what a capture of one is made from. What it says is untrusted:
//! names are cut and the number of windows is bounded.

use sysdeck_client_toolkit::reexports::client::{Connection, Dispatch, QueueHandle, event_created_child};
use sysdeck_client_toolkit::reexports::protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_handle_v1::{
    self, ExtForeignToplevelHandleV1,
};
use sysdeck_client_toolkit::reexports::protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::{
    self, ExtForeignToplevelListV1,
};

use super::seen::Seen;

/// The most windows kept.
const MOST_WINDOWS: usize = 256;
/// The longest title or name of a program kept, and the longest identifier: the protocol says
/// thirty-two characters for it.
const MOST_NAME: usize = 256;
const MOST_IDENTIFIER: usize = 64;

/// A window, as the compositor says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Window {
    /// What tells it from any other for as long as it lives.
    pub identifier: String,
    pub title: String,
    pub app_id: String,
}

/// What is known of one: it is not there once the compositor says it closed.
#[derive(Debug, Default)]
struct Details {
    window: Window,
    closed: bool,
}

impl Details {
    fn apply(&mut self, event: ext_foreign_toplevel_handle_v1::Event) {
        let cut = |text: String, most: usize| text.chars().take(most).collect::<String>();
        match event {
            ext_foreign_toplevel_handle_v1::Event::Title { title } => {
                self.window.title = cut(title, MOST_NAME);
            }
            ext_foreign_toplevel_handle_v1::Event::AppId { app_id } => {
                self.window.app_id = cut(app_id, MOST_NAME);
            }
            ext_foreign_toplevel_handle_v1::Event::Identifier { identifier } => {
                self.window.identifier = cut(identifier, MOST_IDENTIFIER);
            }
            ext_foreign_toplevel_handle_v1::Event::Closed => self.closed = true,
            _ => {}
        }
    }
}

/// A window with what stands for it on the connection (`K`: a handle of the protocol).
struct Known<K> {
    proxy: K,
    details: Details,
}

/// The list. It is generic over what stands for a window so that what it does, which is what
/// is tested, does not need a compositor to make one.
pub struct Windows<K = ExtForeignToplevelHandleV1> {
    list: Vec<Known<K>>,
}

impl<K> Default for Windows<K> {
    fn default() -> Self {
        Self { list: Vec::new() }
    }
}

impl<K: PartialEq> Windows<K> {
    fn add(&mut self, proxy: K) {
        // Those that closed are not kept for ever: they are dropped to make room.
        self.list.retain(|known| !known.details.closed);
        if self.list.len() < MOST_WINDOWS {
            self.list.push(Known {
                proxy,
                details: Details::default(),
            });
        }
    }

    fn apply(&mut self, proxy: &K, event: ext_foreign_toplevel_handle_v1::Event) {
        if let Some(known) = self.list.iter_mut().find(|known| known.proxy == *proxy) {
            known.details.apply(event);
        }
    }

    /// The windows that are open and have said what they are.
    pub fn open(&self) -> Vec<Window> {
        let said = |known: &&Known<K>| {
            !known.details.closed && !known.details.window.identifier.is_empty()
        };
        self.list
            .iter()
            .filter(said)
            .map(|known| known.details.window.clone())
            .collect()
    }

    /// The handle of the window with this identifier, if it is open.
    pub fn handle_of(&self, identifier: &str) -> Option<&K> {
        self.list
            .iter()
            .find(|known| !known.details.closed && known.details.window.identifier == identifier)
            .map(|known| &known.proxy)
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for Seen {
    fn event(
        seen: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            seen.windows.add(toplevel);
        }
    }

    event_created_child!(Seen, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for Seen {
    fn event(
        seen: &mut Self,
        proxy: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        seen.windows.apply(proxy, event);
    }
}

#[cfg(test)]
mod tests;
