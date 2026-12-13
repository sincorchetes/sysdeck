//! The sessions a program has open with the portal. What a program says comes from outside:
//! the number of sessions and the length of every name are bounded before anything is kept.

use std::collections::HashMap;

use crate::sharer::Wanted;

/// Sessions open at once, from every program together.
pub const MOST_SESSIONS: usize = 16;
/// The longest name or path we keep.
pub const MOST_LENGTH: usize = 255;
const SESSION_FOLDER: &str = "/org/freedesktop/portal/desktop/session/";
const REQUEST_FOLDER: &str = "/org/freedesktop/portal/desktop/request/";

/// How far a session has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Created,
    /// What it asked for was understood: the user is asked when it starts.
    Selected,
    Started,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// A path that is not one the portal frontend hands out.
    BadPath,
    TooLong,
    TooMany,
    Duplicate,
    Unknown,
    /// The call comes at a step it does not belong to.
    WrongStep,
}

/// What is kept of a session.
struct Entry {
    step: Step,
    /// What the program asked for.
    wanted: Wanted,
}

#[derive(Default)]
pub struct Sessions {
    open: HashMap<String, Entry>,
}

impl Sessions {
    pub fn create(&mut self, session: &str, app_id: &str) -> Result<(), Refused> {
        check(session, SESSION_FOLDER)?;
        if app_id.len() > MOST_LENGTH {
            return Err(Refused::TooLong);
        }
        if self.open.contains_key(session) {
            return Err(Refused::Duplicate);
        }
        if self.open.len() >= MOST_SESSIONS {
            return Err(Refused::TooMany);
        }
        let entry = Entry {
            step: Step::Created,
            wanted: Wanted::default(),
        };
        self.open.insert(session.to_owned(), entry);
        Ok(())
    }

    /// What the program asked for is understood: the pointer, and screens or windows.
    /// It may be said again until the session starts.
    pub fn select(&mut self, session: &str, wanted: Wanted) -> Result<(), Refused> {
        self.advance(session, Step::Selected)?;
        if let Some(entry) = self.open.get_mut(session) {
            entry.wanted = wanted;
        }
        Ok(())
    }

    /// Moves a session to `to`, if it is at the step before.
    pub fn advance(&mut self, session: &str, to: Step) -> Result<(), Refused> {
        let entry = self.open.get_mut(session).ok_or(Refused::Unknown)?;
        let allowed = match to {
            // What is asked for may be changed until it starts.
            Step::Selected => matches!(entry.step, Step::Created | Step::Selected),
            Step::Started => entry.step == Step::Selected,
            Step::Created => false,
        };
        if !allowed {
            return Err(Refused::WrongStep);
        }
        entry.step = to;
        Ok(())
    }

    /// Whether it was open.
    pub fn close(&mut self, session: &str) -> bool {
        self.open.remove(session).is_some()
    }

    pub fn step_of(&self, session: &str) -> Option<Step> {
        self.open.get(session).map(|entry| entry.step)
    }

    /// What the session asked for: nothing, until it said.
    pub fn wanted(&self, session: &str) -> Wanted {
        self.open
            .get(session)
            .map(|entry| entry.wanted)
            .unwrap_or_default()
    }
}

/// A request handle: only its shape is checked.
pub fn check_request(handle: &str) -> Result<(), Refused> {
    check(handle, REQUEST_FOLDER)
}

fn check(path: &str, folder: &str) -> Result<(), Refused> {
    if path.len() > MOST_LENGTH {
        return Err(Refused::TooLong);
    }
    if !path.starts_with(folder) {
        return Err(Refused::BadPath);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
