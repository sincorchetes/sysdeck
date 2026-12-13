//! The sharer that asks the user in a window of ours, every time, before anything is shared,
//! and then shares what was chosen, a screen or a window, as a stream of PipeWire.

use std::collections::HashMap;
use std::error::Error;
use std::sync::{Mutex, MutexGuard};

use sysdeck_capture::Capturer;
use wayland_client::Connection;

use crate::chooser::choice::Item;
use crate::chooser::{Answer, Chooser};
use crate::sharer::{Kind, Outcome, Pending, Sharer, Stream, Wanted, Withdrawn};
use crate::stream::{self, Share, Source, Started, Target};

pub struct Asking {
    chooser: Chooser,
    connection: Connection,
    /// What each session is sharing.
    shares: Mutex<HashMap<String, Share>>,
}

/// What an item of the list is shared as: what to follow, and what the program is told of it
/// before the pictures say how big they are.
fn source_of(item: &Item, index: usize, pointer: bool) -> (Source, Kind, (i32, i32)) {
    match item {
        Item::Screen(screen) => {
            let source = Source {
                // The screens come first in the list, so the place in it is the place of the
                // screen.
                target: Target::Screen(index),
                pointer,
            };
            (source, Kind::Screen, screen.position)
        }
        Item::Window(window) => {
            let source = Source {
                target: Target::Window(window.identifier.clone()),
                // The pointer is not drawn in a window.
                pointer: false,
            };
            (source, Kind::Window, (0, 0))
        }
    }
}

impl Asking {
    pub fn new(chooser: Chooser, connection: Connection) -> Self {
        Self {
            chooser,
            connection,
            shares: Mutex::new(HashMap::new()),
        }
    }

    fn shares(&self) -> MutexGuard<'_, HashMap<String, Share>> {
        self.shares.lock().unwrap_or_else(|gone| gone.into_inner())
    }

    /// What may be chosen as it is now, so that what was plugged in or opened after the portal
    /// started is there: the screens first, then the windows, of what was asked for.
    fn items(&self, wanted: Wanted) -> Result<Vec<Item>, Box<dyn Error>> {
        let capturer = Capturer::connect(&self.connection)?;
        let mut items = Vec::new();
        if wanted.screens {
            items.extend(capturer.screens().into_iter().map(Item::Screen));
        }
        if wanted.windows {
            items.extend(capturer.windows().into_iter().map(Item::Window));
        }
        Ok(items)
    }

    async fn share_item(&self, session: &str, item: &Item, index: usize, pointer: bool) -> Outcome {
        let (source, kind, position) = source_of(item, index, pointer);
        let (share, started) = stream::start(self.connection.clone(), source);
        match started.await {
            Some(Ok(Started { node, size })) => {
                self.shares().insert(session.to_owned(), share);
                let size = match item {
                    Item::Screen(screen) => screen.size,
                    // A window is as big as its first picture.
                    Item::Window(_) => size,
                };
                Outcome::Streams(vec![Stream {
                    node,
                    kind,
                    position,
                    size,
                }])
            }
            Some(Err(error)) => {
                eprintln!("xdg-desktop-portal-sysdeck: no stream: {error}");
                Outcome::Failed
            }
            None => Outcome::Failed,
        }
    }
}

impl Sharer for Asking {
    fn share<'a>(
        &'a self,
        app_id: &'a str,
        session: &'a str,
        wanted: Wanted,
        withdrawn: Withdrawn,
    ) -> Pending<'a> {
        Box::pin(async move {
            let items = match self.items(wanted) {
                Ok(items) => items,
                Err(error) => {
                    eprintln!("xdg-desktop-portal-sysdeck: nothing to choose from: {error}");
                    return Outcome::Failed;
                }
            };
            eprintln!(
                "xdg-desktop-portal-sysdeck: asking {app_id} about {} items",
                items.len()
            );
            match self
                .chooser
                .ask(app_id, items.clone(), wanted, withdrawn)
                .await
            {
                Answer::Declined => Outcome::Cancelled,
                Answer::Unavailable => Outcome::Failed,
                // The window lists the same items it was given, and no more than it shows.
                Answer::Chose(index) => match items.get(index) {
                    Some(item) => self.share_item(session, item, index, wanted.pointer).await,
                    None => Outcome::Failed,
                },
            }
        })
    }

    /// Dropping the share ends it.
    fn stop(&self, session: &str) {
        self.shares().remove(session);
    }
}

#[cfg(test)]
mod tests;
