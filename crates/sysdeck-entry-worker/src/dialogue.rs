//! One connection of the greeter, from its hello to a user who is in and a session chosen.
//!
//! The greeter is not trusted: a message out of turn closes the connection, a connection is good
//! for [`MAX_ATTEMPTS`] attempts (those it cancels count too), and a session is only ever named by
//! an id that is looked up in the catalog.

use std::io::{Read, Write};

use sysdeck_entry::{
    catalog::{Catalog, Session},
    protocol::{Event, ProtocolError, Reason, Request, VERSION, expect_version},
};
use sysdeck_pam::{Secret, UserName};

use crate::{
    Pam,
    greeter::{Greeter, Interrupt},
};

/// How many logins one connection may try. Guessing across connections is limited by PAM
/// (`pam_faillock`) and by the supervisor.
pub const MAX_ATTEMPTS: usize = 3;

/// A user who is in, the session to start for them, and the greeter, which waits to hear that it
/// was started.
pub struct Ready<L, S> {
    pub login: L,
    pub session: Session,
    pub(crate) greeter: Greeter<S>,
    /// The password of the login, if the worker was asked to keep it and it can be known (see
    /// `greeter.rs`). Wiped when dropped.
    pub password: Option<Secret>,
}

enum Outcome<L> {
    In(L, Option<Secret>),
    Out,
    /// No further attempt is to be taken.
    Over,
}

/// Talks with the greeter at the other end of `link`, which must not buffer. `None` when the
/// connection used up its attempts or PAM ended it; an error closes it too. With `keep_password`
/// the password of the user who gets in is kept in what is returned, for whoever it is to be handed
/// to; otherwise it is not kept at all.
pub fn serve<S, P>(
    link: S,
    pam: &mut P,
    catalog: &Catalog,
    keep_password: bool,
) -> Result<Option<Ready<P::Login, S>>, ProtocolError>
where
    S: Read + Write + 'static,
    P: Pam,
{
    let greeter = Greeter::new(link);
    greeter.keep_password(keep_password);
    greet(&greeter)?;
    let mut attempts = 0;
    while attempts < MAX_ATTEMPTS {
        match greeter.receive()? {
            Request::ListSessions => list(&greeter, catalog)?,
            // Nothing is in progress: a cancel that crossed the end of an attempt.
            Request::Cancel => {}
            Request::Begin { user } => {
                attempts = attempts.saturating_add(1);
                match attempt(&greeter, pam, &user)? {
                    Outcome::In(login, password) => {
                        if let Some(session) = choose(&greeter, catalog)? {
                            return Ok(Some(Ready {
                                login,
                                session,
                                greeter,
                                password,
                            }));
                        }
                    }
                    Outcome::Out => {}
                    Outcome::Over => break,
                }
            }
            _ => return Err(out_of_turn()),
        }
    }
    Ok(None)
}

fn greet<S: Read + Write>(greeter: &Greeter<S>) -> Result<(), ProtocolError> {
    let Request::Hello { version } = greeter.receive()? else {
        return Err(out_of_turn());
    };
    expect_version(version)?;
    greeter.send(&Event::Hello { version: VERSION })
}

fn list<S: Read + Write>(greeter: &Greeter<S>, catalog: &Catalog) -> Result<(), ProtocolError> {
    greeter.send(&Event::Sessions(catalog.infos()))
}

/// The user is not looked up before PAM: one that does not exist takes the same path.
fn attempt<S, P>(
    greeter: &Greeter<S>,
    pam: &mut P,
    user: &str,
) -> Result<Outcome<P::Login>, ProtocolError>
where
    S: Read + Write + 'static,
    P: Pam,
{
    // A name that cannot be a user's is answered as a wrong password: a person may type it. It is
    // not written down, as it could be a password typed in the wrong place.
    let Ok(user) = UserName::new(user) else {
        crate::note(
            &mut std::io::stderr(),
            "refused a name that cannot be a user's",
        );
        greeter.send(&Event::Rejected)?;
        return Ok(Outcome::Out);
    };
    greeter.forget_password();
    let result = pam.authorize(&user, Box::new(greeter.clone()));
    // Looked at first: a module that ignores a cancel and says yes must not let anyone in.
    match greeter.take_interrupt() {
        Some(Interrupt::Broken(error)) => return Err(error),
        Some(Interrupt::Cancelled) => return Ok(Outcome::Out),
        None => {}
    }
    match result {
        Ok(login) => {
            let password = greeter.take_password();
            greeter.send(&Event::Ready)?;
            Ok(Outcome::In(login, password))
        }
        Err(refusal) => {
            greeter.send(&refusal.event())?;
            Ok(if refusal.aborts() {
                Outcome::Over
            } else {
                Outcome::Out
            })
        }
    }
}

/// Waits for the session of a user who is in; `None` if the greeter gives up.
fn choose<S: Read + Write>(
    greeter: &Greeter<S>,
    catalog: &Catalog,
) -> Result<Option<Session>, ProtocolError> {
    loop {
        match greeter.receive()? {
            Request::Start { session } => match catalog.find(&session) {
                Some(found) => return Ok(Some(found.clone())),
                None => greeter.send(&Event::Failed(Reason::UnknownSession))?,
            },
            Request::ListSessions => list(greeter, catalog)?,
            Request::Cancel => return Ok(None),
            _ => return Err(out_of_turn()),
        }
    }
}

fn out_of_turn() -> ProtocolError {
    ProtocolError::Malformed("a message out of turn")
}

#[cfg(test)]
mod tests;
