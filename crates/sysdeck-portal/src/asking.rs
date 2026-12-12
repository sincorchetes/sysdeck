//! The sharer that asks the user in a window of ours, every time, before anything is shared,
//! and then shares the screen chosen as a stream of PipeWire.

use std::collections::HashMap;
use std::error::Error;
use std::sync::{Mutex, MutexGuard};

use wayland_client::Connection;

use crate::chooser::{Answer, Chooser};
use crate::sharer::{Outcome, Pending, Sharer, Stream, Withdrawn};
use crate::stream::{self, Share, Source};
use sysdeck_capture::{Capturer, Screen};

pub struct Asking {
    chooser: Chooser,
    connection: Connection,
    /// What each session is sharing.
    shares: Mutex<HashMap<String, Share>>,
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

    /// The screens as they are now, so those plugged in after the portal started are there.
    fn screens(&self) -> Result<Vec<Screen>, Box<dyn Error>> {
        Ok(Capturer::connect(&self.connection)?.screens())
    }

    async fn share_screen(&self, session: &str, source: Source, screen: Screen) -> Outcome {
        let (share, node) = stream::start(self.connection.clone(), source);
        match node.await {
            Some(Ok(node)) => {
                self.shares().insert(session.to_owned(), share);
                Outcome::Streams(vec![Stream {
                    node,
                    position: screen.position,
                    size: screen.size,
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
        pointer: bool,
        withdrawn: Withdrawn,
    ) -> Pending<'a> {
        Box::pin(async move {
            let screens = match self.screens() {
                Ok(screens) => screens,
                Err(error) => {
                    eprintln!("xdg-desktop-portal-sysdeck: no screens: {error}");
                    return Outcome::Failed;
                }
            };
            match self.chooser.ask(app_id, screens.clone(), withdrawn).await {
                Answer::Declined => Outcome::Cancelled,
                Answer::Unavailable => Outcome::Failed,
                // The window lists the same screens it was given, and no more than it shows.
                Answer::Chose(index) => match screens.into_iter().nth(index) {
                    Some(screen) => {
                        let source = Source {
                            screen: index,
                            pointer,
                        };
                        self.share_screen(session, source, screen).await
                    }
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
