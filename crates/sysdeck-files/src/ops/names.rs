//! What a name may be, and the names a taken one is turned into.

use std::{fmt, io};

/// The longest name, in bytes: the limit of the file systems.
const MAX_BYTES: usize = 255;
/// How many names are tried for something that is taken before giving up.
pub(super) const ATTEMPTS: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameProblem {
    Empty,
    /// `.` and `..` are places, not names.
    Reserved,
    /// A name is one step: it has no `/` and no NUL.
    NotOneStep,
    ControlCharacter,
    TooLong,
}

impl fmt::Display for NameProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "a name is needed",
            Self::Reserved => "that name means a place, not a file",
            Self::NotOneStep => "a name cannot have a slash in it",
            Self::ControlCharacter => "a name cannot have control characters",
            Self::TooLong => "that name is too long",
        })
    }
}

impl From<NameProblem> for io::Error {
    fn from(problem: NameProblem) -> Self {
        Self::new(io::ErrorKind::InvalidInput, problem.to_string())
    }
}

/// Whether `name` can be the name of one file or folder.
pub fn check_name(name: &str) -> Result<(), NameProblem> {
    if name.is_empty() {
        Err(NameProblem::Empty)
    } else if name == "." || name == ".." {
        Err(NameProblem::Reserved)
    } else if name.contains('/') {
        Err(NameProblem::NotOneStep)
    } else if name.chars().any(char::is_control) {
        Err(NameProblem::ControlCharacter)
    } else if name.len() > MAX_BYTES {
        Err(NameProblem::TooLong)
    } else {
        Ok(())
    }
}

/// `name`, then `name (2)`, `name (3)`...: the extension stays at the end. A name that would
/// be too long is left out.
pub(super) fn candidates(name: &str) -> impl Iterator<Item = String> + '_ {
    let (stem, extension) = match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    };
    (1..=ATTEMPTS)
        .map(move |n| {
            if n == 1 {
                name.to_owned()
            } else {
                format!("{stem} ({n}){extension}")
            }
        })
        .filter(|candidate| candidate.len() <= MAX_BYTES)
}

#[cfg(test)]
mod tests;
