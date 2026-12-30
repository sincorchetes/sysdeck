//! What the panel says of what happened, in the words of the user.

use rust_i18n::t;

use crate::{
    agent,
    job::{Done, Failure},
    store::Error,
};

pub fn done(done: &Done) -> String {
    match done {
        Done::Made(name) => t!("done_made", name = name),
        Done::Deleted(name) => t!("done_deleted", name = name),
        Done::Commented(name) => t!("done_commented", name = name),
        Done::Passphrase(name) => t!("done_passphrase", name = name),
        Done::Loaded(name) => t!("done_loaded", name = name),
        Done::Unloaded(name) => t!("done_unloaded", name = name),
        Done::Refreshed => t!("done_refreshed"),
    }
    .into_owned()
}

pub fn failure(failure: &Failure) -> String {
    match failure {
        Failure::Store(error) => store(error),
        Failure::Agent(agent::Error::NoAgent) => t!("fail_no_agent").into_owned(),
        Failure::Agent(agent::Error::Stranger) => t!("fail_agent_stranger").into_owned(),
        Failure::Agent(agent::Error::Refused) => t!("fail_agent_refused").into_owned(),
        Failure::Agent(agent::Error::Broken) => t!("fail_agent_broken").into_owned(),
    }
}

fn store(error: &Error) -> String {
    match error {
        Error::Missing => t!("fail_missing"),
        Error::BadName => t!("form_bad_name"),
        Error::Exists => t!("fail_exists"),
        Error::Changed => t!("fail_changed"),
        Error::Passphrase => t!("fail_passphrase"),
        Error::NoPrivate => t!("fail_no_private"),
        Error::Other(reason) => t!("fail_other", reason = reason),
    }
    .into_owned()
}
