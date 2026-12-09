//! Why the session was not started. The program only ever reports one: it either replaces itself
//! with the session, or says why it did not and exits with a failure.

use std::{fmt, io};

#[derive(Debug)]
pub enum Error {
    /// The way it was started is wrong.
    Usage(&'static str),
    /// The environment it was given on its input is not valid.
    Environment(&'static str),
    NotRoot,
    UnknownUser,
    /// A user that may not log in: uid 0.
    Refused(&'static str),
    /// A descriptor other than 0, 1 and 2 was inherited.
    InheritedDescriptor(i32),
    /// A call of the system failed: which, and why.
    Step(&'static str, io::Error),
    /// The drop did not leave the process as the user and nobody else. Nothing is run.
    StillPrivileged(&'static str),
    /// The worker that started it is already gone.
    ParentGone,
    /// The session could not be started.
    Exec(io::Error),
}

impl Error {
    /// For `map_err`: `step("setgid")` gives a function from the error of that call.
    pub fn step(what: &'static str) -> impl FnOnce(io::Error) -> Self {
        move |error| Self::Step(what, error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(why) => write!(
                f,
                "usage: sysdeck-session-exec USER PROGRAM [ARG...]: {why}"
            ),
            Self::Environment(why) => write!(f, "the environment it was given is not valid: {why}"),
            Self::NotRoot => write!(f, "it must be started as root"),
            Self::UnknownUser => write!(f, "the user does not exist"),
            Self::Refused(why) => write!(f, "refused: {why}"),
            Self::InheritedDescriptor(fd) => {
                write!(
                    f,
                    "it inherited an open descriptor ({fd}) that it was not meant to"
                )
            }
            Self::Step(what, error) => write!(f, "{what} failed: {error}"),
            Self::StillPrivileged(why) => write!(f, "dropping privileges did not work: {why}"),
            Self::ParentGone => write!(f, "the process that started it is gone"),
            Self::Exec(error) => write!(f, "the session could not be started: {error}"),
        }
    }
}

impl std::error::Error for Error {}
