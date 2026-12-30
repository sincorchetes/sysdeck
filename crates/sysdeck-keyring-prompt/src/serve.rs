//! `org.sysdeck.KeyringPrompt1` on the connection to the door of the keyring: the keyring asks,
//! the box on the screen answers. What the user types goes back to the keyring in a pipe, so only
//! the keyring may ask: it is served on no bus, only on the connection that `door` made to the
//! keyring, peer to peer, so nobody else can call it.

use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use sysdeck_core::keyring::{
    pipe,
    prompt::{Action, Kind, detail},
};
use tokio::sync::oneshot;
use zbus::{OwnedFd, fdo, interface};

use crate::ask::{Question, Wants};

/// More tries than the keyring gives; what is said above this is not believed.
const MOST_TRIES: u32 = 99;

/// Puts a question on the screen. False if there is no screen to put it on.
type Tell = Box<dyn Fn(Question) -> bool + Send + Sync>;

pub struct Prompter {
    tell: Tell,
    busy: Arc<AtomicBool>,
}

/// One question at a time is on the screen: it is let go when the answer is given, however.
struct OnTheScreen(Arc<AtomicBool>);

impl Drop for OnTheScreen {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Longest path of a program that is shown; what is said above this is cut.
const MOST_PROGRAM: usize = 256;

/// Who asks and for what, of an `allow` question. What the caller says is shown to the user, so
/// it is cut and has no control characters (a path may have a new line, and a box that shows
/// one could be made to say something else).
fn wanted(kind: Kind, details: &HashMap<String, String>) -> fdo::Result<Option<Wants>> {
    if kind != Kind::Allow {
        return Ok(None);
    }
    let program: String = details
        .get(detail::PROGRAM)
        .map(|path| path.chars().filter(|c| !c.is_control()).collect::<String>())
        .map(|path| path.chars().take(MOST_PROGRAM).collect())
        .filter(|path: &String| !path.is_empty())
        .ok_or_else(|| fdo::Error::InvalidArgs("no program".into()))?;
    let action = details
        .get(detail::ACTION)
        .and_then(|word| Action::parse(word))
        .ok_or_else(|| fdo::Error::InvalidArgs("no action".into()))?;
    Ok(Some(Wants { program, action }))
}

#[interface(name = "org.sysdeck.KeyringPrompt1")]
impl Prompter {
    /// Shows the question and waits for the user.
    async fn ask(
        &self,
        kind: &str,
        details: HashMap<String, String>,
    ) -> fdo::Result<(bool, OwnedFd)> {
        let kind =
            Kind::parse(kind).ok_or_else(|| fdo::Error::InvalidArgs("not a question".into()))?;
        let attempts_left = details
            .get(detail::ATTEMPTS_LEFT)
            .and_then(|left| left.parse::<u32>().ok())
            .map(|left| left.min(MOST_TRIES));
        let wants = wanted(kind, &details)?;
        if self
            .busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(fdo::Error::LimitsExceeded("a question is open".into()));
        }
        let _open = OnTheScreen(self.busy.clone());
        let (reply, answer) = oneshot::channel();
        let question = Question {
            kind,
            wants,
            attempts_left,
            login_changed: details
                .get(detail::LOGIN_CHANGED)
                .is_some_and(|said| said == "1"),
            reply,
        };
        if !(self.tell)(question) {
            return Err(fdo::Error::Failed("there is no screen".into()));
        }
        // A box that is gone without answering is a question closed.
        let typed = answer.await.ok().flatten();
        let given = pipe::give(typed.as_ref().map_or("", |typed| typed.as_str()))
            .map_err(|_| fdo::Error::Failed("the answer could not be given".into()))?;
        Ok((typed.is_some(), given.into()))
    }
}

/// The prompter, which `tell` puts the questions of on the screen.
pub fn prompter(tell: impl Fn(Question) -> bool + Send + Sync + 'static) -> Prompter {
    Prompter {
        tell: Box::new(tell),
        busy: Arc::default(),
    }
}

/// For the tests: the prompter of `tell` served on one end of a pair of sockets, peer to peer as
/// at the door, and the other end, which is the keyring's.
#[cfg(test)]
pub async fn served(
    tell: impl Fn(Question) -> bool + Send + Sync + 'static,
) -> (zbus::Connection, zbus::Connection) {
    use zbus::connection::Builder;
    let (keyring, ours) = std::os::unix::net::UnixStream::pair().unwrap();
    let keyring = Builder::unix_stream(keyring)
        .server(zbus::Guid::generate())
        .p2p()
        .build();
    let ours = Builder::unix_stream(ours)
        .p2p()
        .serve_at(sysdeck_core::keyring::prompt::PATH, prompter(tell))
        .build();
    let (keyring, ours) = tokio::join!(keyring, ours);
    (ours.unwrap(), keyring.unwrap())
}

#[cfg(test)]
mod tests;
