//! What the user said to programs that asked for the secrets, *always* and *never*, **for each
//! action**: reading and writing are asked and kept apart, so a yes to reading lets nothing be
//! written or deleted (finding A-04 of the audit of 2026-12-29). The list is kept by the vault
//! (one internal entry, see `state/grants.rs`); this is the list and its text, it reads and
//! writes nothing.

use serde::{Deserialize, Serialize};
use sysdeck_core::keyring::prompt::Action;

use crate::peer::Program;

/// Most programs that are remembered. With the longest path that is kept (512) the list fits in
/// the 64 KiB that the vault allows for a secret.
pub const MOST_PROGRAMS: usize = 64;
/// Most bytes of the text of the list that are read.
pub const MOST_TEXT: usize = 60 * 1024;

/// What is remembered of a program, for one action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Standing {
    Always,
    Never,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The list is as long as it can be, and the program is not in it.
    Full,
    /// The text is not a list, or is too long.
    Unreadable,
}

/// What was said of one program, for reading and for writing.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Standings {
    pub read: Option<Standing>,
    pub write: Option<Standing>,
}

impl Standings {
    fn of(&self, action: Action) -> Option<Standing> {
        match action {
            Action::Read => self.read,
            Action::Write => self.write,
        }
    }

    fn set(&mut self, action: Action, standing: Standing) {
        match action {
            Action::Read => self.read = Some(standing),
            Action::Write => self.write = Some(standing),
        }
    }
}

/// A line of the text. `standing` is the one word of the lists written before the actions were
/// apart: an old *always* is taken for reading only, and an old *never* for both.
#[derive(Serialize, Deserialize)]
struct Line {
    exe: String,
    hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    standing: Option<Standing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    read: Option<Standing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    write: Option<Standing>,
}

impl Line {
    /// What the line says; a line that says nothing is not a line of the list.
    fn standings(&self) -> Option<Standings> {
        let mut standings = Standings {
            read: self.read,
            write: self.write,
        };
        match self.standing {
            Some(Standing::Always) => {
                standings.read = standings.read.or(Some(Standing::Always));
            }
            Some(Standing::Never) => {
                standings.read = standings.read.or(Some(Standing::Never));
                standings.write = standings.write.or(Some(Standing::Never));
            }
            None => {}
        }
        (standings != Standings::default()).then_some(standings)
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Grants(Vec<(Program, Standings)>);

impl Grants {
    /// What was said of the program for `action`, if anything: the same path **and** the same
    /// hash, and that action.
    pub fn standing(&self, program: &Program, action: Action) -> Option<Standing> {
        self.0
            .iter()
            .find(|(known, _)| known == program)
            .and_then(|(_, standings)| standings.of(action))
    }

    /// Whether any program may always do `action`: when none may, nobody needs to be told apart.
    pub fn anyone_always(&self, action: Action) -> bool {
        self.0
            .iter()
            .any(|(_, standings)| standings.of(action) == Some(Standing::Always))
    }

    /// Remembers what the user said of `action`, in place of what was said before of it; what
    /// was said of the other action stays. What was said of other versions of the file at that
    /// path (the same path, another hash) is forgotten, for both actions: the file there now is
    /// the one the user answered for, and every update of a program would otherwise take one more
    /// place of the list, until no answer could be kept. Nothing is let in by it: a version that
    /// comes back is asked again. Says how many versions were forgotten.
    pub fn set(
        &mut self,
        program: Program,
        action: Action,
        standing: Standing,
    ) -> Result<usize, Error> {
        let before = self.0.len();
        self.0
            .retain(|(known, _)| known.exe != program.exe || known.hash == program.hash);
        let forgotten = before.saturating_sub(self.0.len());
        self.insert(program, action, standing)?;
        Ok(forgotten)
    }

    /// Writes down what was said of `action` for this very program, and nothing else.
    fn insert(
        &mut self,
        program: Program,
        action: Action,
        standing: Standing,
    ) -> Result<(), Error> {
        if let Some(held) = self.0.iter_mut().find(|(known, _)| *known == program) {
            held.1.set(action, standing);
            return Ok(());
        }
        if self.0.len() >= MOST_PROGRAMS {
            return Err(Error::Full);
        }
        let mut standings = Standings::default();
        standings.set(action, standing);
        self.0.push((program, standings));
        Ok(())
    }

    /// Forgets the program, for both actions; true if it was there.
    pub fn forget(&mut self, program: &Program) -> bool {
        let before = self.0.len();
        self.0.retain(|(known, _)| known != program);
        self.0.len() != before
    }

    pub fn programs(&self) -> impl Iterator<Item = (&Program, Standings)> {
        self.0
            .iter()
            .map(|(program, standings)| (program, *standings))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn to_text(&self) -> String {
        let lines: Vec<Line> = self
            .0
            .iter()
            .map(|(program, standings)| Line {
                exe: program.exe.clone(),
                hash: program.hash.clone(),
                standing: None,
                read: standings.read,
                write: standings.write,
            })
            .collect();
        serde_json::to_string(&lines).unwrap_or_else(|_| "[]".to_owned())
    }

    /// The list that `text` says. Bounded before it is read: too long, or with too many
    /// programs, or a line that says nothing, is not a list.
    pub fn from_text(text: &str) -> Result<Self, Error> {
        if text.len() > MOST_TEXT {
            return Err(Error::Unreadable);
        }
        let lines: Vec<Line> = serde_json::from_str(text).map_err(|_| Error::Unreadable)?;
        let mut grants = Self::default();
        for line in lines {
            let standings = line.standings().ok_or(Error::Unreadable)?;
            let program = Program {
                exe: line.exe,
                hash: line.hash,
            };
            grants.put(program, standings)?;
        }
        Ok(grants)
    }

    /// A line read from the text: a program named twice keeps the last word for each action. A
    /// list read back is the list that was kept, so no other version is forgotten here.
    fn put(&mut self, program: Program, standings: Standings) -> Result<(), Error> {
        for (action, said) in [
            (Action::Read, standings.read),
            (Action::Write, standings.write),
        ] {
            if let Some(standing) = said {
                self.insert(program.clone(), action, standing)
                    .map_err(|_| Error::Unreadable)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
