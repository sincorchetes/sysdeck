//! `org.freedesktop.ScreenSaver` on the session bus: how a game, a player or a browser asks for
//! the screen not to dim, blank or lock while it is in use (what SDL, Steam, Firefox and Chromium
//! call). GNOME's `gsd-screensaver-proxy` answers the same calls.
//!
//! Only the two calls that matter are served. A hold is the caller's: only it can end it, and it
//! ends by itself when the caller leaves the bus, so a game that crashes cannot keep the screen
//! on. What programs write in their calls is not kept, and the number of holds is bounded.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
};

use futures_util::StreamExt;
use tokio::sync::watch;
use zbus::{Connection, fdo::DBusProxy, fdo::RequestNameFlags, interface, message::Header};

pub const NAME: &str = "org.freedesktop.ScreenSaver";
/// The two places programs look for it.
const PATHS: [&str; 2] = ["/org/freedesktop/ScreenSaver", "/ScreenSaver"];

/// More than any session needs; further requests are refused.
const MOST: usize = 64;
/// One program asking again and again is a program in a loop.
const MOST_PER_CALLER: usize = 8;

/// Who holds each cookie.
#[derive(Debug, Default)]
pub struct Holds {
    last: u32,
    by_cookie: HashMap<u32, String>,
}

impl Holds {
    /// A new hold for `caller`, or `None` when there are too many.
    pub fn add(&mut self, caller: &str) -> Option<u32> {
        let mine = self.by_cookie.values().filter(|c| *c == caller).count();
        if self.by_cookie.len() >= MOST || mine >= MOST_PER_CALLER {
            return None;
        }
        // Never zero, which programs take for "nothing", and never one in use.
        let cookie = loop {
            self.last = self.last.wrapping_add(1);
            if self.last != 0 && !self.by_cookie.contains_key(&self.last) {
                break self.last;
            }
        };
        self.by_cookie.insert(cookie, caller.to_owned());
        Some(cookie)
    }

    /// Ends a hold, only if it is `caller`'s.
    pub fn remove(&mut self, cookie: u32, caller: &str) -> bool {
        let is_theirs = self.by_cookie.get(&cookie).is_some_and(|c| c == caller);
        is_theirs && self.by_cookie.remove(&cookie).is_some()
    }

    /// Ends every hold of a caller that left the bus.
    pub fn forget(&mut self, caller: &str) {
        self.by_cookie.retain(|_, held_by| held_by != caller);
    }

    pub fn is_held(&self) -> bool {
        !self.by_cookie.is_empty()
    }
}

struct Shared {
    holds: Mutex<Holds>,
    tell: watch::Sender<bool>,
}

impl Shared {
    fn holds(&self) -> MutexGuard<'_, Holds> {
        // Every change is one call, so a panic cannot leave it half done.
        self.holds.lock().unwrap_or_else(|gone| gone.into_inner())
    }

    fn changed(&self, holds: &Holds) {
        self.tell.send_replace(holds.is_held());
    }
}

struct Saver(Arc<Shared>);

#[interface(name = "org.freedesktop.ScreenSaver")]
impl Saver {
    fn inhibit(
        &self,
        _application_name: String,
        _reason_for_inhibit: String,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<u32> {
        let caller = caller_of(&header)?;
        let mut holds = self.0.holds();
        let cookie = holds
            .add(&caller)
            .ok_or_else(|| zbus::fdo::Error::LimitsExceeded("too many holds".to_owned()))?;
        self.0.changed(&holds);
        Ok(cookie)
    }

    fn un_inhibit(&self, cookie: u32, #[zbus(header)] header: Header<'_>) -> zbus::fdo::Result<()> {
        let caller = caller_of(&header)?;
        let mut holds = self.0.holds();
        if holds.remove(cookie, &caller) {
            self.0.changed(&holds);
        }
        Ok(())
    }
}

fn caller_of(header: &Header<'_>) -> zbus::fdo::Result<String> {
    header
        .sender()
        .map(|sender| sender.to_string())
        .ok_or_else(|| zbus::fdo::Error::Failed("no sender".to_owned()))
}

/// Takes the name and serves it. The answer is whether anything asks for the screen to be left
/// as it is; it changes when a program asks, stops asking or leaves.
pub async fn serve(connection: &Connection) -> zbus::Result<watch::Receiver<bool>> {
    let (tell, listen) = watch::channel(false);
    let shared = Arc::new(Shared {
        holds: Mutex::new(Holds::default()),
        tell,
    });
    for path in PATHS {
        connection
            .object_server()
            .at(path, Saver(shared.clone()))
            .await?;
    }
    // Heard from before the name is taken, so nobody leaves unseen.
    let mut owners = DBusProxy::new(connection)
        .await?
        .receive_name_owner_changed()
        .await?;
    // Not waiting in line: if another program is the screen saver, it stays so.
    connection
        .request_name_with_flags(NAME, RequestNameFlags::DO_NOT_QUEUE)
        .await?;
    tokio::spawn(async move {
        while let Some(signal) = owners.next().await {
            let Ok(args) = signal.args() else { continue };
            if args.new_owner().is_none() {
                let mut holds = shared.holds();
                holds.forget(args.name().as_str());
                shared.changed(&holds);
            }
        }
    });
    Ok(listen)
}

#[cfg(test)]
mod tests;
