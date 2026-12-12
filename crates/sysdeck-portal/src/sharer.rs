//! What the portal asks of whatever shows the window to choose and then captures: it is behind
//! a trait so that the D-Bus side does not depend on the screen or on PipeWire.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A screen being shared, as the program that asked sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stream {
    /// The node of PipeWire the picture comes out of.
    pub node: u32,
    pub position: (i32, i32),
    pub size: (i32, i32),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "a real sharer comes with steps 2b to 2d")
    )]
    Streams(Vec<Stream>),
    /// The user said no, or closed the window.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "a real sharer comes with steps 2b to 2d")
    )]
    Cancelled,
    Failed,
}

/// The program that asked took its request back: the sharer looks at it while it waits.
#[derive(Debug, Clone, Default)]
pub struct Withdrawn(Arc<AtomicBool>);

impl Withdrawn {
    pub fn withdraw(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the window to choose looks at it (step 2c)")
    )]
    pub fn is_withdrawn(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

pub type Pending<'a> = Pin<Box<dyn Future<Output = Outcome> + Send + 'a>>;

pub trait Sharer: Send + Sync + 'static {
    /// Asks the user, every time, what to share, and starts sharing it.
    fn share<'a>(&'a self, app_id: &'a str, session: &'a str, withdrawn: Withdrawn) -> Pending<'a>;

    /// The session ended: whatever it shared stops.
    fn stop(&self, session: &str);
}

/// Until there is a window to choose and a capture to share, nothing is shared.
pub struct Unavailable;

impl Sharer for Unavailable {
    fn share<'a>(&'a self, _: &'a str, _: &'a str, _: Withdrawn) -> Pending<'a> {
        Box::pin(async {
            eprintln!("xdg-desktop-portal-sysdeck: there is nothing to share the screen with yet");
            Outcome::Failed
        })
    }

    fn stop(&self, _: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn withdrawing_is_seen_by_every_copy() {
        let asked = Withdrawn::default();
        let seen = asked.clone();
        assert!(!seen.is_withdrawn());
        asked.withdraw();
        assert!(seen.is_withdrawn());
    }
}
