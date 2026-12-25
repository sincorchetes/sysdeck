//! What the user wants of the monitors, as sysdeck writes it (`sysdeck-monitors`): read again
//! when its files change. A change on trial is forgotten after a while, so a screen left black
//! comes back even if sysdeck is gone.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use sysdeck_compositor::reexports::calloop::generic::Generic;
use sysdeck_compositor::reexports::calloop::timer::{TimeoutAction, Timer};
use sysdeck_compositor::reexports::calloop::{Interest, LoopHandle, Mode, PostAction};
use sysdeck_monitors::{
    Entry, Folders, Projection, Watch, Wish, read, step, update, wish_of, with, write,
};

use crate::app::App;
use crate::monitors::percent_of;
use crate::state::State;
use crate::tint::Tints;

/// Longer than sysdeck waits to be told to keep a change.
const TRIAL: Duration = Duration::from_secs(20);

/// What a shortcut asks of the size of things.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sizing {
    Larger,
    Smaller,
    Automatic,
}

impl Sizing {
    /// The scale to want, from the one in use.
    fn from(self, now: u16) -> Option<u16> {
        match self {
            Self::Larger => Some(step(now, true)),
            Self::Smaller => Some(step(now, false)),
            Self::Automatic => None,
        }
    }
}

#[derive(Default)]
pub struct Wishes {
    /// `None` while nested: the monitors are the host's.
    folders: Option<Folders>,
    entries: Vec<Entry>,
    trial: Vec<Entry>,
    /// Which trial a timer was set for.
    trials: u64,
    /// The color of each monitor: the night light and the curves of profiles.
    pub tints: Tints,
}

impl Wishes {
    pub fn of(&self, name: &str) -> Wish {
        wish_of(&self.entries, name)
    }

    /// The folders the files are in; none while nested.
    pub fn folders(&self) -> Option<&Folders> {
        self.folders.as_ref()
    }

    /// A session with its files in these folders, for the tests.
    #[cfg(test)]
    pub fn in_folders(folders: Folders) -> Self {
        Self {
            folders: Some(folders),
            ..Self::default()
        }
    }

    /// Reads the file of the color again. True if what is wanted of it changed.
    pub fn read_color(&mut self) -> bool {
        let file = self
            .folders
            .as_ref()
            .map(|folders| folders.config.join("color"));
        file.is_some_and(|file| self.tints.read_again(&file))
    }

    /// Reads both files again. True if what is wanted changed.
    fn read_again(&mut self) -> bool {
        let Some(folders) = &self.folders else {
            return false;
        };
        let load = |path: PathBuf| {
            read(&path).unwrap_or_else(|error| {
                eprintln!("sysdeck-wm: {}: {error}", path.display());
                Vec::new()
            })
        };
        let saved = load(folders.saved());
        self.trial = load(folders.trial());
        let wanted = self.trial.iter().cloned().fold(saved, with);
        let changed = wanted != self.entries;
        self.entries = wanted;
        changed
    }
}

impl State {
    /// Reads what is wanted before the monitors are first set up, and from then on.
    pub fn follow_wishes(&mut self, events: &LoopHandle<'static, App>) {
        let Some(folders) = Folders::of_user(&self.socket) else {
            return eprintln!("sysdeck-wm: no folder to be told about the monitors in");
        };
        // One left by a session that ended badly.
        let _ = fs::remove_file(folders.trial());
        let watch = Watch::of(&folders);
        self.wishes.folders = Some(folders);
        self.wishes.read_again();
        self.wishes.read_color();
        let inserted = watch.map_err(|error| error.to_string()).and_then(|watch| {
            let source = Generic::new(watch, Interest::READ, Mode::Level);
            events
                .insert_source(source, |_, watch, app| {
                    watch.taken();
                    app.wishes_changed();
                    Ok(PostAction::Continue)
                })
                .map_err(|error| error.to_string())
        });
        if let Err(error) = inserted {
            eprintln!("sysdeck-wm: the monitors will not follow sysdeck: {error}");
        }
    }

    /// A shortcut changes the size of things on the screen with the keyboard: what is chosen is
    /// saved for that screen, and read back like any other wish.
    pub fn resize_screen(&mut self, sizing: Sizing) {
        let (Some(folders), Some(output)) = (&self.wishes.folders, self.current_output()) else {
            return;
        };
        let (name, now, path) = (output.name(), percent_of(output), folders.saved());
        // One turn with the Display panel, which changes the same file.
        let saved = update(&path, |saved| {
            let wish = Wish {
                scale: sizing.from(now),
                ..wish_of(&saved, &name)
            };
            with(saved, Entry::wanted(&name, wish))
        });
        if let Err(error) = saved {
            eprintln!("sysdeck-wm: could not keep the size of {name}: {error}");
        }
    }

    /// The key of the projector: the screens go to the next way of being used. It is saved like
    /// any other choice, and read back; with one screen there is nothing to do.
    pub fn project_screens(&mut self) {
        let Some(folders) = &self.wishes.folders else {
            return;
        };
        let changed = read(&folders.seen()).and_then(|seen| {
            if seen.len() < 2 {
                return Ok(());
            }
            let next = Projection::of(&seen).next();
            update(&folders.saved(), |saved| next.apply(&seen, saved))
        });
        if let Err(error) = changed {
            eprintln!("sysdeck-wm: could not change the way the screens are used: {error}");
        }
    }

    /// Writes the monitors there are, for sysdeck to show.
    pub fn tell_monitors(&self, monitors: &[Entry]) {
        let Some(folders) = &self.wishes.folders else {
            return;
        };
        if let Err(error) = write(&folders.seen(), monitors) {
            eprintln!("sysdeck-wm: could not tell the monitors: {error}");
        }
    }

    /// The session ends: what was said of it is no longer true.
    pub fn forget_session_files(&self) {
        if let Some(folders) = &self.wishes.folders {
            let _ = fs::remove_dir_all(&folders.session);
        }
    }
}

impl App {
    fn wishes_changed(&mut self) {
        // The same folders hold the request to dim.
        self.state.follow_dim();
        self.state.follow_pick();
        self.state.follow_record_request();
        self.state.follow_focus_request();
        let before = self.state.wishes.trial.clone();
        let changed = self.state.wishes.read_again();
        if self.state.wishes.trial != before && !self.state.wishes.trial.is_empty() {
            self.end_trial_later();
        }
        if changed {
            self.screen.set_up_again(&mut self.state);
        }
        if self.state.wishes.read_color() {
            self.screen.tint(&self.state);
        }
    }

    fn end_trial_later(&mut self) {
        self.state.wishes.trials = self.state.wishes.trials.wrapping_add(1);
        let this = self.state.wishes.trials;
        let timer = Timer::from_duration(TRIAL);
        let inserted = self.events.insert_source(timer, move |_, _, app| {
            let wishes = &app.state.wishes;
            // Removing it is a change like any other, which is then read.
            if wishes.trials == this
                && let Some(folders) = &wishes.folders
            {
                let _ = fs::remove_file(folders.trial());
            }
            TimeoutAction::Drop
        });
        if let Err(error) = inserted {
            eprintln!("sysdeck-wm: a change on trial will not be undone: {error}");
        }
    }
}
