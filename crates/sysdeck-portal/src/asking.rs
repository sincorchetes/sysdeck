//! The sharer that asks the user in a window of ours, every time, before anything is shared.

use std::sync::{Mutex, MutexGuard};

use crate::capture::{Capturer, Screen};
use crate::chooser::{Answer, Chooser};
use crate::sharer::{Outcome, Pending, Sharer, Withdrawn};

pub struct Asking {
    chooser: Chooser,
    capturer: Mutex<Capturer>,
}

impl Asking {
    pub fn new(chooser: Chooser, capturer: Capturer) -> Self {
        Self {
            chooser,
            capturer: Mutex::new(capturer),
        }
    }

    fn capturer(&self) -> MutexGuard<'_, Capturer> {
        self.capturer
            .lock()
            .unwrap_or_else(|gone| gone.into_inner())
    }

    fn screens(&self) -> Vec<Screen> {
        self.capturer().screens()
    }
}

impl Sharer for Asking {
    fn share<'a>(
        &'a self,
        app_id: &'a str,
        _session: &'a str,
        withdrawn: Withdrawn,
    ) -> Pending<'a> {
        Box::pin(async move {
            match self.chooser.ask(app_id, self.screens(), withdrawn).await {
                Answer::Declined => Outcome::Cancelled,
                Answer::Unavailable => Outcome::Failed,
                Answer::Chose(index) => {
                    // The stream over PipeWire is the next step: the choice is made and
                    // there is nothing to share it with yet.
                    eprintln!("xdg-desktop-portal-sysdeck: screen {index} chosen, no stream yet");
                    Outcome::Failed
                }
            }
        })
    }

    fn stop(&self, _session: &str) {}
}
