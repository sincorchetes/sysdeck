//! The windows of the compositor, as it lists them to the programs that may see the screen
//! (`ext-foreign-toplevel-list`, the protocol itself being `sysdeck_client_toolkit`'s): what a
//! capture of one is made from. What it says is untrusted: names are cut and the number of
//! windows is bounded.

use sysdeck_client_toolkit::delegate_foreign_toplevel_list;
use sysdeck_client_toolkit::foreign_toplevel_list::ForeignToplevelListHandler;
use sysdeck_client_toolkit::reexports::protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1;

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

fn cut(text: String, most: usize) -> String {
    text.chars().take(most).collect()
}

impl Details {
    fn said_title(&mut self, title: String) {
        self.window.title = cut(title, MOST_NAME);
    }

    fn said_app_id(&mut self, app_id: String) {
        self.window.app_id = cut(app_id, MOST_NAME);
    }

    fn said_identifier(&mut self, identifier: String) {
        self.window.identifier = cut(identifier, MOST_IDENTIFIER);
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
                details: Default::default(),
            });
        }
    }

    /// Does `what` to the window of `proxy`, if it is in the list: what is said of one that is
    /// not there is nothing.
    fn with(&mut self, proxy: &K, what: impl FnOnce(&mut Details)) {
        if let Some(known) = self.list.iter_mut().find(|known| known.proxy == *proxy) {
            what(&mut known.details);
        }
    }

    fn said_title(&mut self, proxy: &K, title: String) {
        self.with(proxy, |details| details.said_title(title));
    }

    fn said_app_id(&mut self, proxy: &K, app_id: String) {
        self.with(proxy, |details| details.said_app_id(app_id));
    }

    fn said_identifier(&mut self, proxy: &K, identifier: String) {
        self.with(proxy, |details| details.said_identifier(identifier));
    }

    fn said_closed(&mut self, proxy: &K) {
        self.with(proxy, |details| details.closed = true);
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

impl ForeignToplevelListHandler for Seen {
    fn toplevel_added(&mut self, handle: ExtForeignToplevelHandleV1) {
        self.windows.add(handle);
    }

    fn title(&mut self, handle: &ExtForeignToplevelHandleV1, title: String) {
        self.windows.said_title(handle, title);
    }

    fn app_id(&mut self, handle: &ExtForeignToplevelHandleV1, app_id: String) {
        self.windows.said_app_id(handle, app_id);
    }

    fn identifier(&mut self, handle: &ExtForeignToplevelHandleV1, identifier: String) {
        self.windows.said_identifier(handle, identifier);
    }

    fn closed(&mut self, handle: &ExtForeignToplevelHandleV1) {
        self.windows.said_closed(handle);
    }
}

delegate_foreign_toplevel_list!(Seen);

#[cfg(test)]
mod tests;
