//! What the user said to programs that asked for the secrets, *always* and *never*: the list that
//! the vault keeps (one internal entry, see `state/grants.rs`). This is the list and its text; it
//! reads and writes nothing.

use serde::{Deserialize, Serialize};

use crate::peer::Program;

/// Most programs that are remembered. With the longest path that is kept (512) the list fits in
/// the 64 KiB that the vault allows for a secret.
pub const MOST_PROGRAMS: usize = 64;
/// Most bytes of the text of the list that are read.
pub const MOST_TEXT: usize = 60 * 1024;

/// What is remembered of a program.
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

#[derive(Serialize, Deserialize)]
struct Line {
    exe: String,
    hash: String,
    standing: Standing,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Grants(Vec<(Program, Standing)>);

impl Grants {
    /// What was said of the program, if anything: the same path **and** the same hash.
    pub fn standing(&self, program: &Program) -> Option<Standing> {
        self.0
            .iter()
            .find(|(known, _)| known == program)
            .map(|(_, standing)| *standing)
    }

    /// Remembers what the user said, in place of what was said before of the same program.
    pub fn set(&mut self, program: Program, standing: Standing) -> Result<(), Error> {
        if let Some(held) = self.0.iter_mut().find(|(known, _)| *known == program) {
            held.1 = standing;
            return Ok(());
        }
        if self.0.len() >= MOST_PROGRAMS {
            return Err(Error::Full);
        }
        self.0.push((program, standing));
        Ok(())
    }

    /// Forgets the program; true if it was there.
    pub fn forget(&mut self, program: &Program) -> bool {
        let before = self.0.len();
        self.0.retain(|(known, _)| known != program);
        self.0.len() != before
    }

    pub fn programs(&self) -> impl Iterator<Item = (&Program, Standing)> {
        self.0
            .iter()
            .map(|(program, standing)| (program, *standing))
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
            .map(|(program, standing)| Line {
                exe: program.exe.clone(),
                hash: program.hash.clone(),
                standing: *standing,
            })
            .collect();
        serde_json::to_string(&lines).unwrap_or_else(|_| "[]".to_owned())
    }

    /// The list that `text` says. Bounded before it is read: too long, or with too many
    /// programs, is not a list.
    pub fn from_text(text: &str) -> Result<Self, Error> {
        if text.len() > MOST_TEXT {
            return Err(Error::Unreadable);
        }
        let lines: Vec<Line> = serde_json::from_str(text).map_err(|_| Error::Unreadable)?;
        let mut grants = Self::default();
        for line in lines {
            let program = Program {
                exe: line.exe,
                hash: line.hash,
            };
            grants
                .set(program, line.standing)
                .map_err(|_| Error::Unreadable)?;
        }
        Ok(grants)
    }
}

#[cfg(test)]
mod tests;
