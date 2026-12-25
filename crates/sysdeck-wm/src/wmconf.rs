//! The file `wm.conf` of the user: shortcuts of their own, and what follows in
//! `docs/design/compositor.md` ("The file `wm.conf`"). It is the user's and untrusted: its size,
//! its lines and its words are bounded before anything is kept, and a file with any mistake is
//! not used at all (each mistake is told with its line, and the file of before stays).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sysdeck_compositor::input::keyboard::{Keysym, ModifiersState};
use sysdeck_monitors::Folders;

use crate::keys::Action;
use crate::ruling::{Stamp, read, stamp_of};
use crate::state::State;
use crate::swipe::Swipes;

mod apply;
pub mod behavior;
mod combo;
mod gesture;
pub mod input;
mod parse;
mod verb;
pub(crate) mod words;

use combo::Combo;

/// The name of the file, in the folder of the configuration.
const FILE: &str = "wm.conf";
/// The longest line, and the most bindings and turned-off shortcuts.
const LONGEST_LINE: usize = 512;
const MOST_BINDINGS: usize = 256;
/// The most programs that start with the session.
const MOST_STARTUP: usize = 32;
/// The file is looked at again after this long, at the earliest, when a key is pressed.
const LOOK_AGAIN: Duration = Duration::from_secs(2);

/// What the file says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WmConf {
    binds: HashMap<Combo, Action>,
    unbound: HashSet<Combo>,
    /// The program and the arguments of each `exec`, told by their place (`Action::Exec`).
    commands: Vec<Vec<String>>,
    /// The settings of the keyboard and the pointers.
    input: input::Input,
    /// How the focus follows and where the workspaces are shown.
    behavior: behavior::Behavior,
    /// What the swipes of the touchpad do, and when.
    swipes: Swipes,
    /// The program and the arguments of each program that starts with the session.
    startup: Vec<Vec<String>>,
}

/// What the file says about a key that was pressed.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    /// A binding of the file.
    Bound(Action),
    /// The shortcut that is built in is turned off: the key goes to the program.
    Unbound,
    /// Nothing: the built-in shortcuts decide.
    Nothing,
}

impl WmConf {
    pub fn parse(text: &str) -> Result<Self, Vec<crate::rules::Problem>> {
        parse::parse(text)
    }

    pub fn find(&self, modifiers: &ModifiersState, bare: bool, key: Keysym) -> Found {
        let combos = Combo::held(modifiers, bare, key);
        if let Some(action) = combos.iter().find_map(|combo| self.binds.get(combo)) {
            return Found::Bound(*action);
        }
        match combos.iter().any(|combo| self.unbound.contains(combo)) {
            true => Found::Unbound,
            false => Found::Nothing,
        }
    }

    pub fn input(&self) -> &input::Input {
        &self.input
    }

    pub fn behavior(&self) -> &behavior::Behavior {
        &self.behavior
    }

    pub fn swipes(&self) -> &Swipes {
        &self.swipes
    }

    pub fn startup(&self) -> &[Vec<String>] {
        &self.startup
    }

    /// The program and arguments that `Action::Exec(at)` starts.
    pub fn command(&self, at: usize) -> Option<&[String]> {
        self.commands.get(at).map(Vec::as_slice)
    }
}

/// The file as it was last read, and when.
#[derive(Default)]
pub struct Loaded {
    conf: WmConf,
    stamp: Option<Stamp>,
    looked: Option<Instant>,
}

impl Loaded {
    pub fn conf(&self) -> &WmConf {
        &self.conf
    }

    /// Reads the file again if it changed, but looks at it only now and then, and says whether
    /// what it says is another thing now. A file that is gone leaves nothing; one with
    /// mistakes is told and the one of before stays.
    pub fn refresh(&mut self, file: &Path) -> bool {
        if self.looked.is_some_and(|at| at.elapsed() < LOOK_AGAIN) {
            return false;
        }
        self.looked = Some(Instant::now());
        let now = stamp_of(file);
        if now == self.stamp {
            return false;
        }
        self.stamp = now;
        if now.is_none() {
            return std::mem::take(&mut self.conf) != WmConf::default();
        }
        match read(file).map(|text| WmConf::parse(&text)) {
            Ok(Ok(conf)) => return std::mem::replace(&mut self.conf, conf) != self.conf,
            Ok(Err(problems)) => {
                for problem in problems {
                    eprintln!(
                        "sysdeck-wm: {FILE}, line {}: {}; the file of before stays",
                        problem.line, problem.what
                    );
                }
            }
            Err(error) => {
                eprintln!("sysdeck-wm: {FILE} was not read: {error}; the file of before stays")
            }
        }
        false
    }
}

impl State {
    pub(super) fn wmconf_file(&self) -> Option<PathBuf> {
        Folders::of_user(&self.socket).map(|folders| folders.config.join(FILE))
    }

    /// What the swipes of the touchpads do now: the file is read again first, if it is time.
    pub fn swipes(&mut self) -> &Swipes {
        self.reload_wmconf();
        self.wmconf.conf().swipes()
    }

    /// What a key does: a binding of `wm.conf`, or nothing if the file turned its shortcut
    /// off, or the shortcut that is built in.
    pub fn shortcut_for(
        &mut self,
        modifiers: &ModifiersState,
        held: &ModifiersState,
        key: Keysym,
    ) -> Option<Action> {
        self.reload_wmconf();
        match self.wmconf.conf().find(modifiers, self.bare, key) {
            Found::Bound(action) => Some(action),
            Found::Unbound => None,
            Found::Nothing => crate::keys::action(held, key),
        }
    }
}

#[cfg(test)]
mod exec_tests;
#[cfg(test)]
mod tests;
