//! The sharer that asks the user in a window of ours, every time, before anything is shared,
//! and then shares what was chosen, a screen or a window, as a stream of PipeWire.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use wayland_client::Connection;

use crate::beat::Beat;
use crate::chooser::choice::Item;
use crate::chooser::{Answer, Chooser};
use crate::listing::{Listing, Snapshot};
use crate::sharer::{Kind, Outcome, Pending, Sharer, Stream, Wanted, Withdrawn};
use crate::stream::{self, Share, Source, Started, Target};

pub struct Asking {
    chooser: Chooser,
    listing: Listing,
    connection: Connection,
    /// Asked for by each stream, for as long as it lasts.
    beat: Beat,
    /// What each session is sharing.
    shares: Mutex<HashMap<String, Vec<Share>>>,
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
                // The pointer is drawn in it, over the part of it that is over the window.
                pointer,
            };
            (source, Kind::Window, (0, 0))
        }
    }
}

/// What may be chosen of what there is: the screens first, then the windows, of what was
/// asked for.
fn items_of(now: Snapshot, wanted: Wanted) -> Vec<Item> {
    let screens = if wanted.screens {
        now.screens
    } else {
        Vec::new()
    };
    let windows = if wanted.windows {
        now.windows
    } else {
        Vec::new()
    };
    let screens = screens.into_iter().map(Item::Screen);
    screens
        .chain(windows.into_iter().map(Item::Window))
        .collect()
}

impl Asking {
    pub fn new(chooser: Chooser, listing: Listing, connection: Connection, beat: Beat) -> Self {
        Self {
            chooser,
            listing,
            connection,
            beat,
            shares: Mutex::new(HashMap::new()),
        }
    }

    fn shares(&self) -> MutexGuard<'_, HashMap<String, Vec<Share>>> {
        self.shares.lock().unwrap_or_else(|gone| gone.into_inner())
    }

    /// Starts the stream of one thing. `None` if it could not be followed.
    async fn stream_of(&self, item: &Item, index: usize, pointer: bool) -> Option<(Share, Stream)> {
        let (source, kind, position) = source_of(item, index, pointer);
        let (share, started) = stream::start(self.connection.clone(), source, &self.beat);
        match started.await {
            Some(Ok(Started { node, size })) => {
                let size = match item {
                    Item::Screen(screen) => screen.size,
                    // A window is as big as its first picture.
                    Item::Window(_) => size,
                };
                let stream = Stream {
                    node,
                    kind,
                    position,
                    size,
                };
                Some((share, stream))
            }
            Some(Err(error)) => {
                eprintln!("xdg-desktop-portal-sysdeck: no stream: {error}");
                None
            }
            None => None,
        }
    }

    /// One stream for each thing chosen, or none at all: what was already started when one
    /// fails is stopped by dropping it.
    async fn share_items(
        &self,
        session: &str,
        chosen: &[usize],
        items: &[Item],
        pointer: bool,
    ) -> Outcome {
        let mut shares = Vec::new();
        let mut streams = Vec::new();
        for &index in chosen {
            // The window lists the same items it was given, and no more than it shows.
            let Some(item) = items.get(index) else {
                return Outcome::Failed;
            };
            let Some((share, stream)) = self.stream_of(item, index, pointer).await else {
                return Outcome::Failed;
            };
            shares.push(share);
            streams.push(stream);
        }
        self.shares().insert(session.to_owned(), shares);
        Outcome::Streams(streams)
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
            let items = items_of(self.listing.now(), wanted);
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
                Answer::Chose(chosen) => {
                    self.share_items(session, &chosen, &items, wanted.pointer)
                        .await
                }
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
