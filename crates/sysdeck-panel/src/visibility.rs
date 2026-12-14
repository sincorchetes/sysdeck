//! Which panel is on screen, for the jobs that sample something now and then. A panel is
//! opened once and its jobs go on for as long as the program runs, so one that reads the
//! processes every second would do it, and wake the program to draw, for a panel nobody
//! is looking at. The shell says which panel is shown; a job of the others rests.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use tokio::sync::watch;

#[derive(Debug, Default)]
struct Shown {
    /// The panel that is on screen, if any.
    panel: Option<&'static str>,
    /// One flag for each panel that has a job looking at it.
    flags: HashMap<&'static str, watch::Sender<bool>>,
}

/// What the shell keeps: which panel is on screen, and who is told when that changes.
#[derive(Debug, Clone, Default)]
pub struct Visibility {
    shown: Arc<Mutex<Shown>>,
}

impl Visibility {
    fn lock(&self) -> std::sync::MutexGuard<'_, Shown> {
        // What is kept is a name and some flags: a panic elsewhere leaves them usable.
        self.shown
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// What a job of this panel looks at to know whether the panel is on screen.
    pub fn watch(&self, panel: &'static str) -> Seen {
        let mut shown = self.lock();
        let on_screen = shown.panel == Some(panel);
        let flag = shown
            .flags
            .entry(panel)
            .or_insert_with(|| watch::channel(on_screen).0);
        Seen(Some(flag.subscribe()))
    }

    /// Says which panel is on screen: it is, and the others are not. `None` when none is.
    pub fn show_only(&self, panel: Option<&'static str>) {
        let mut shown = self.lock();
        shown.panel = panel;
        for (name, flag) in &shown.flags {
            let wanted = Some(*name) == panel;
            flag.send_if_modified(|now| std::mem::replace(now, wanted) != wanted);
        }
    }
}

/// How a job sees whether its panel is on screen.
#[derive(Debug, Clone, Default)]
pub struct Seen(Option<watch::Receiver<bool>>);

impl Seen {
    /// For what has no shell to say: it is always on screen.
    pub fn always() -> Self {
        Self(None)
    }

    pub fn is_shown(&self) -> bool {
        self.0.as_ref().is_none_or(|flag| *flag.borrow())
    }

    /// Waits until the panel is on screen; at once if it is. If the shell is gone nothing
    /// will ever show it, and the job finds that out when it sends.
    pub async fn shown(&mut self) {
        if let Some(flag) = &mut self.0 {
            let _ = flag.wait_for(|shown| *shown).await;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
