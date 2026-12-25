//! The rules of windows of the user (`rules.rs`), read from `wm-rules.conf` in the folder of
//! the configuration of sysdeck and applied to a window when it has its names. The file is
//! looked at again whenever a window is to be ruled and read only if it changed; one that has
//! errors is told in the log with the line of each and the last good rules stay.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sysdeck_compositor::wayland::shell::xdg::ToplevelSurface;
use sysdeck_monitors::Folders;
use sysdeck_wm_tree::WindowId;

use crate::rules::{Action, MOST_BYTES, Rules};
use crate::state::State;
use crate::toplevels::names;

/// The name of the file, in the folder of the configuration.
const FILE: &str = "wm-rules.conf";

/// What says that the file is the same as when it was read.
pub(crate) type Stamp = (SystemTime, u64);

#[derive(Default)]
pub struct Ruling {
    rules: Rules,
    stamp: Option<Stamp>,
    /// The windows whose rules were applied: once is all, the user moves them after.
    applied: HashSet<WindowId>,
}

impl Ruling {
    /// Whether a rule lets this window tear.
    pub fn tears(&self, app: &str, title: &str) -> bool {
        self.rules.tears(app, title)
    }

    pub fn forget(&mut self, window: WindowId) {
        self.applied.remove(&window);
    }

    /// Reads the file again if it changed. A file that is gone leaves no rules.
    fn refresh(&mut self, file: &Path) {
        let now = stamp_of(file);
        if now == self.stamp {
            return;
        }
        self.stamp = now;
        if now.is_none() {
            self.rules = Rules::default();
            return;
        }
        match read(file).map(|text| Rules::parse(&text)) {
            Ok(Ok(rules)) => self.rules = rules,
            Ok(Err(problems)) => {
                for problem in problems {
                    eprintln!(
                        "sysdeck-wm: {FILE}, line {}: {}; the rules of before stay",
                        problem.line, problem.what
                    );
                }
            }
            Err(error) => {
                eprintln!("sysdeck-wm: {FILE} was not read: {error}; the rules of before stay")
            }
        }
    }
}

pub(crate) fn stamp_of(file: &Path) -> Option<Stamp> {
    let meta = fs::metadata(file).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// The text of the file, if it is a plain file of a reasonable size.
pub(crate) fn read(file: &Path) -> io::Result<String> {
    let opened = File::open(file)?;
    let meta = opened.metadata()?;
    if !meta.is_file() || meta.len() > MOST_BYTES {
        return Err(io::Error::other(format!(
            "it is not a plain file of at most {MOST_BYTES} bytes"
        )));
    }
    let mut text = String::new();
    opened.take(MOST_BYTES).read_to_string(&mut text)?;
    Ok(text)
}

/// Whether a window has no names yet and has not drawn: nothing is decided about it.
fn is_unnamed(title: &str, app: &str, drawn: bool) -> bool {
    title.is_empty() && app.is_empty() && !drawn
}

/// `Some(true)` if the last of float and tile that the actions say is float, `Some(false)` if
/// it is tile, `None` if neither is said.
fn float_verdict(actions: &[Action]) -> Option<bool> {
    actions.iter().rev().find_map(|action| match action {
        Action::Float => Some(true),
        Action::Tile => Some(false),
        _ => None,
    })
}

impl State {
    fn rules_file(&self) -> Option<PathBuf> {
        Folders::of_user(&self.socket).map(|folders| folders.config.join(FILE))
    }

    /// Rules a window that is opening. Whether it floats comes at every call, for it can be
    /// said before the window draws; the rest, once it has drawn and its names are what they
    /// will be. `Some(true)` is that a rule floats it, `Some(false)` that one tiles it.
    pub fn apply_rules(
        &mut self,
        id: WindowId,
        top: &ToplevelSurface,
        drawn: bool,
    ) -> Option<bool> {
        let (title, app) = names(top);
        if is_unnamed(&title, &app, drawn) {
            return None;
        }
        if let Some(file) = self.rules_file() {
            self.ruling.refresh(&file);
        }
        let actions = self.ruling.rules.actions_for(&app, &title);
        if drawn && self.ruling.applied.insert(id) {
            self.apply_once(id, &actions);
        }
        float_verdict(&actions)
    }

    /// What is done to a window only the once.
    fn apply_once(&mut self, id: WindowId, actions: &[Action]) {
        let mut changed = false;
        for action in actions {
            match *action {
                Action::Fullscreen => {
                    self.desktop.set_fullscreen(id, true);
                    changed = true;
                }
                Action::Workspace(number) => changed |= self.desktop.send_window_to(id, number),
                _ => {}
            }
        }
        if changed {
            self.arrange();
        }
    }
}

#[cfg(test)]
mod tests;
