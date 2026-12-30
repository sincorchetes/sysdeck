//! The sessions a program has open with the portal. What a program says comes from outside:
//! the number of sessions and the length of every name are bounded before anything is kept.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use crate::sharer::Wanted;

/// Sessions open at once, from every program together.
pub const MOST_SESSIONS: usize = 16;
/// Sessions of one connection at once, and how long one that was only created is kept when
/// another needs its place: one program held all of them, never going on, and nobody else could
/// share the screen (finding A-49 of the audit of 2026-12-29).
pub const MOST_PER_CALLER: usize = 4;
pub const IDLE: Duration = Duration::from_secs(60);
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
    /// When it was created.
    since: Instant,
}

#[derive(Default)]
pub struct Sessions {
    open: HashMap<String, Entry>,
}

/// The connection a session is of: the part of its path that the frontend makes of the name of
/// the caller (`…/session/1_42/token`).
fn caller_of(session: &str) -> &str {
    let rest = session.strip_prefix(SESSION_FOLDER).unwrap_or(session);
    rest.split_once('/').map_or(rest, |(caller, _)| caller)
}

impl Sessions {
    pub fn create(&mut self, session: &str, app_id: &str) -> Result<(), Refused> {
        self.create_at(session, app_id, Instant::now())
    }

    pub(crate) fn create_at(
        &mut self,
        session: &str,
        app_id: &str,
        now: Instant,
    ) -> Result<(), Refused> {
        check(session, SESSION_FOLDER)?;
        if app_id.len() > MOST_LENGTH {
            return Err(Refused::TooLong);
        }
        if self.open.contains_key(session) {
            return Err(Refused::Duplicate);
        }
        // What was only created a while ago and never went on gives its place.
        self.open.retain(|_, entry| {
            entry.step != Step::Created || now.saturating_duration_since(entry.since) < IDLE
        });
        let caller = caller_of(session);
        let held = self
            .open
            .keys()
            .filter(|open| caller_of(open) == caller)
            .count();
        if self.open.len() >= MOST_SESSIONS || held >= MOST_PER_CALLER {
            return Err(Refused::TooMany);
        }
        let entry = Entry {
            step: Step::Created,
            wanted: Wanted::default(),
            since: now,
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
