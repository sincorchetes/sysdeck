//! What is read and written, on a task and never on the thread that draws.

use sysdeck_mimeapps::{
    Dirs, Error, MimeApps, add_association, remove_association, save_user, set_default,
    unset_default,
};

use crate::load::{Loaded, Unusable, load};

/// What the user asked to change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    SetDefault,
    UnsetDefault,
    Add,
    Remove,
}

/// A change to the user's file, pinned to the file as the user saw it.
#[derive(Debug, Clone)]
pub struct Change {
    pub op: Op,
    pub mime: String,
    /// The desktop file id; none for `UnsetDefault`.
    pub id: String,
    pub loaded: MimeApps,
}

#[derive(Debug, Clone)]
pub enum Request {
    Reload,
    Write(Change),
}

/// How a write ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Done(Op),
    /// Somebody else wrote the file meanwhile: nothing was written.
    Changed,
    Failed(String),
}

/// The answer to a request: how the write ended (none for a reload) and the files as they are
/// now, read again after every write.
#[derive(Debug)]
pub struct Reply {
    pub outcome: Option<Outcome>,
    pub now: Result<Loaded, Unusable>,
}

pub fn run(dirs: &Dirs, request: Request) -> Reply {
    let outcome = match request {
        Request::Reload => None,
        Request::Write(change) => Some(write(dirs, &change)),
    };
    Reply {
        outcome,
        now: load(dirs),
    }
}

fn write(dirs: &Dirs, change: &Change) -> Outcome {
    let result = changed(change).and_then(|new| save_user(dirs, &change.loaded, &new));
    match result {
        Ok(()) => Outcome::Done(change.op),
        Err(Error::Changed) => Outcome::Changed,
        Err(error) => Outcome::Failed(error.to_string()),
    }
}

fn changed(change: &Change) -> Result<MimeApps, Error> {
    let (apps, mime, id) = (&change.loaded, &change.mime, &change.id);
    match change.op {
        Op::SetDefault => set_default(apps, mime, id),
        Op::UnsetDefault => unset_default(apps, mime),
        Op::Add => add_association(apps, mime, id),
        Op::Remove => remove_association(apps, mime, id),
    }
}

#[cfg(test)]
mod tests;
