//! The window where the user chooses what to share, every time. It lives on a thread of its
//! own, with its own queue on the connection the compositor gave the portal; the D-Bus side
//! asks it and awaits the answer.

pub mod choice;
mod paint;
mod window;

use std::error::Error;
use std::sync::mpsc;
use std::thread;

use smithay_client_toolkit::reexports::calloop::channel;
use wayland_client::Connection;

use crate::beat::Beat;
use crate::oneshot;
use crate::sharer::Wanted;
use crate::sharer::Withdrawn;
use choice::Item;

/// One question for the user.
pub struct Ask {
    /// What the program calls itself: it may say anything.
    app: String,
    items: Vec<Item>,
    /// What the program asked for: it says what the window tells the user.
    wanted: Wanted,
    answer: oneshot::Sender<Option<Vec<usize>>>,
    withdrawn: Withdrawn,
}

/// What came of asking.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// The user chose these of the list, in its order: never none.
    Chose(Vec<usize>),
    /// The user said no, or closed the window.
    Declined,
    /// There was no window to ask with, or it was busy.
    Unavailable,
}

pub struct Chooser {
    asks: channel::Sender<Ask>,
    /// The window waits for the compositor while it is open: the beat goes on until it is not.
    beat: Beat,
}

impl Chooser {
    /// Starts the thread of the window. Fails if the compositor does not give it a layer.
    pub fn start(connection: Connection, beat: Beat) -> Result<Self, Box<dyn Error>> {
        let (tell, asks) = channel::channel();
        let (ready, started) = mpsc::channel();
        thread::spawn(move || {
            if let Err(error) = window::run(&connection, asks, &ready) {
                // Only heard if it failed before it was ready.
                let _ = ready.send(Err(error.to_string()));
                eprintln!("xdg-desktop-portal-sysdeck: the window ended: {error}");
            }
        });
        match started.recv() {
            Ok(Ok(())) => Ok(Self { asks: tell, beat }),
            Ok(Err(error)) => Err(error.into()),
            Err(_) => Err("the window did not start".into()),
        }
    }

    /// Asks which of `items` to share. `withdrawn` closes the window if the program that
    /// asked takes its request back.
    pub async fn ask(
        &self,
        app: &str,
        items: Vec<Item>,
        wanted: Wanted,
        withdrawn: Withdrawn,
    ) -> Answer {
        // Held until the answer: the window is open and waits for the compositor meanwhile.
        let _needed = self.beat.needed();
        let (answer, waiting) = oneshot::channel();
        let ask = Ask {
            app: app.to_owned(),
            items,
            wanted,
            answer,
            withdrawn,
        };
        if self.asks.send(ask).is_err() {
            return Answer::Unavailable;
        }
        match waiting.await {
            Some(Some(indexes)) => Answer::Chose(indexes),
            Some(None) => Answer::Declined,
            None => Answer::Unavailable,
        }
    }
}
