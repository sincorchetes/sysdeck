//! Asking the user for the password when a program needs the vault open: the service shows
//! nothing itself, it calls a prompter (`sysdeck_core::keyring::prompt`) and tries what it
//! answers. Only one question is on the screen at a time.

use std::{collections::HashMap, sync::Arc};

use futures_util::future::BoxFuture;
use sysdeck_core::keyring::prompt::{Action, Kind, PrompterProxy, Verdict, detail};
use zbus::Connection;
use zeroize::Zeroizing;

use crate::{
    pipe,
    shared::{Shared, blocking},
    state::Error,
};

/// Tries that a wrong password gets before the service gives up.
pub const MOST_TRIES: u32 = 5;

/// Why the vault is not open after asking.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The user closed the question.
    Cancelled,
    /// There is nobody to ask: no prompter runs and none could be started.
    NoPrompter,
    /// Every answer was wrong.
    TooManyTries,
    /// The vault could not be opened or made, for a reason that asking again does not mend.
    State(StateFailure),
}

/// What the state said, with no secret in it, so that it can be compared.
#[derive(Debug, PartialEq, Eq)]
pub struct StateFailure(pub String);

/// Whoever can show a question and give back what the user typed.
pub trait Prompter: Send + Sync {
    /// `None` if the user cancelled; an error if there is nobody to ask. With `login_changed`
    /// the box says that the password of the login changed, and asks for the previous one.
    fn ask(
        &self,
        kind: Kind,
        attempts_left: Option<u32>,
        login_changed: bool,
    ) -> BoxFuture<'_, Result<Option<Zeroizing<String>>, Unreachable>>;

    /// Asks whether the program at `program` may do `action` with the secrets. `None` if the
    /// user closed the box. A prompter that does not know how to ask is `Unreachable`, which is
    /// a no.
    fn allow(
        &self,
        _program: &str,
        _action: Action,
    ) -> BoxFuture<'_, Result<Option<Verdict>, Unreachable>> {
        Box::pin(async { Err(Unreachable) })
    }
}

/// There is no prompter to ask.
#[derive(Debug)]
pub struct Unreachable;

/// Opens the vault by asking for the password, or makes it if there is none. `Ok(true)` if it
/// was opened now, `Ok(false)` if it was open already (somebody else's question did it).
pub async fn unlock(shared: &Arc<Shared>, prompter: &dyn Prompter) -> Result<bool, Refused> {
    // One at a time: whoever comes while a question is open waits, and finds it answered.
    let _asking = shared.asking.lock().await;
    let mut left = None;
    for tried in 0..MOST_TRIES {
        let (exists, open) = shared.with(|state, _| (state.exists(), state.is_unlocked()));
        if open {
            return Ok(false);
        }
        let kind = if exists { Kind::Unlock } else { Kind::Create };
        let changed = shared.with(|state, now| state.login_changed(now));
        let Some(password) = prompter
            .ask(kind, left, changed)
            .await
            .map_err(|Unreachable| Refused::NoPrompter)?
        else {
            return Err(Refused::Cancelled);
        };
        match try_password(shared, exists, password).await {
            Ok(()) => return Ok(true),
            Err(Error::Password) => left = Some(MOST_TRIES - tried - 1),
            Err(other) => return Err(Refused::State(StateFailure(format!("{other:?}")))),
        }
    }
    Err(Refused::TooManyTries)
}

async fn try_password(
    shared: &Arc<Shared>,
    exists: bool,
    password: Zeroizing<String>,
) -> Result<(), Error> {
    blocking(shared, move |state, now| {
        if exists {
            state.unlock(password.as_bytes(), now)
        } else {
            state.create(password.as_bytes(), now)
        }
    })
    .await
}

/// The prompter that the session bus has: `sysdeck-keyring-prompt`, which the bus starts.
pub struct OnTheBus(pub Connection);

impl Prompter for OnTheBus {
    fn ask(
        &self,
        kind: Kind,
        attempts_left: Option<u32>,
        login_changed: bool,
    ) -> BoxFuture<'_, Result<Option<Zeroizing<String>>, Unreachable>> {
        Box::pin(async move {
            let prompter = PrompterProxy::new(&self.0).await.map_err(|_| Unreachable)?;
            let mut details = HashMap::new();
            if let Some(left) = attempts_left {
                details.insert(detail::ATTEMPTS_LEFT.to_owned(), left.to_string());
            }
            if login_changed {
                details.insert(detail::LOGIN_CHANGED.to_owned(), "1".to_owned());
            }
            let (answered, fd) = prompter
                .ask(kind.name(), details)
                .await
                .map_err(|_| Unreachable)?;
            let text = pipe::take(fd.into()).map_err(|_| Unreachable)?;
            Ok(answered.then_some(text))
        })
    }

    fn allow(
        &self,
        program: &str,
        action: Action,
    ) -> BoxFuture<'_, Result<Option<Verdict>, Unreachable>> {
        let details = HashMap::from([
            (detail::PROGRAM.to_owned(), program.to_owned()),
            (detail::ACTION.to_owned(), action.word().to_owned()),
        ]);
        Box::pin(async move {
            let prompter = PrompterProxy::new(&self.0).await.map_err(|_| Unreachable)?;
            let (answered, fd) = prompter
                .ask(Kind::Allow.name(), details)
                .await
                .map_err(|_| Unreachable)?;
            let word = pipe::take(fd.into()).map_err(|_| Unreachable)?;
            if !answered {
                return Ok(None);
            }
            Verdict::parse(&word).map(Some).ok_or(Unreachable)
        })
    }
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod allow_tests;
