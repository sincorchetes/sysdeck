//! The session of a user who is in: opened with PAM, started as the user once the greeter is gone,
//! waited for and closed. On every way out the PAM session is closed.

use std::{
    error::Error,
    fmt,
    io::{self, Read, Write},
    process::ExitStatus,
};

use sysdeck_entry::{
    catalog::Session,
    protocol::{Event, ProtocolError, Reason},
};
use sysdeck_pam::{EnvName, EnvValue, Failure, InvalidName, TtyName, UserName};

use crate::{
    AccountError, Accounts, AuthorizedLogin, Environment, HandOver, Launcher, OpenLogin, Ready,
    account_of, greeter::Greeter,
};

/// Where the session is shown: decided by the supervisor, never by the greeter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seat {
    pub name: String,
    pub vt: u32,
}

/// The last virtual terminal Linux has.
const MAX_VT: u32 = 63;

impl Seat {
    /// From the arguments of the worker: `SEAT VT`.
    pub fn from_args(mut args: impl Iterator<Item = String>) -> Option<Self> {
        let (name, vt) = (args.next()?, args.next()?);
        let vt: u32 = vt.parse().ok()?;
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
        let named = name.starts_with("seat") && name.len() <= 64 && name.chars().all(plain);
        (named && (1..=MAX_VT).contains(&vt) && args.next().is_none()).then_some(Self { name, vt })
    }
}

#[derive(Debug)]
pub enum SessionError {
    Account(AccountError),
    Pam(Failure),
    /// The seat or the session has a value that cannot be given to PAM.
    Value(InvalidName),
    /// The greeter gave up, said something, or stayed on the screen: nothing was started.
    Greeter(ProtocolError),
    Launch(io::Error),
    /// What went wrong once the greeter had been told that the session starts, and had left: the
    /// login itself worked.
    AfterGreeter(Box<SessionError>),
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Account(error) => write!(f, "{error}"),
            Self::Pam(failure) => write!(f, "{failure} (PAM code {})", failure.code()),
            Self::Value(error) => write!(f, "{error}"),
            Self::Greeter(error) => write!(f, "the greeter did not leave: {error}"),
            Self::Launch(error) => write!(f, "the session could not be run: {error}"),
            Self::AfterGreeter(error) => write!(f, "{error}"),
        }
    }
}

impl Error for SessionError {}

struct Opened<O> {
    login: O,
    user: UserName,
    environment: Environment,
}

/// Starts the session of `ready` and returns how it ended, when it ends. If there is a `keyring`
/// and the login gave a password to hand over, it is handed over once the session is open and
/// the greeter has left, and a failure to do so is said and is no reason to keep the user out.
pub fn run_session<L, S>(
    ready: Ready<L, S>,
    seat: &Seat,
    accounts: &impl Accounts,
    launcher: &mut impl Launcher,
    keyring: Option<&mut dyn HandOver>,
) -> Result<ExitStatus, SessionError>
where
    L: AuthorizedLogin,
    S: Read + Write,
{
    let Ready {
        login,
        session,
        greeter,
        password,
    } = ready;
    let opened = open(login, &session, seat, accounts)
        // PAM may talk to the greeter while it opens; a greeter that gave up gets no session.
        .and_then(|opened| match greeter.take_interrupt() {
            None => Ok(opened),
            Some(interrupt) => Err(SessionError::Greeter(interrupt.into())),
        })
        .inspect_err(|error| tell_failure(&greeter, error))?;
    hand_over(&greeter)?;
    if let (Some(keyring), Some(password)) = (keyring, password)
        && let Err(error) = keyring.give(&opened.user, &opened.environment, password)
    {
        crate::note(
            &mut io::stderr(),
            &format!("the password of the login was not handed to the keyring: {error}"),
        );
    }
    let status = launcher
        .run(&opened.user, &session.command, &opened.environment)
        .map_err(SessionError::Launch);
    let closed = opened.login.close().map_err(SessionError::Pam);
    let after_greeter = |error| SessionError::AfterGreeter(Box::new(error));
    let status = status.map_err(after_greeter)?;
    closed.map_err(after_greeter)?;
    Ok(status)
}

fn open<L: AuthorizedLogin>(
    mut login: L,
    session: &Session,
    seat: &Seat,
    accounts: &impl Accounts,
) -> Result<Opened<L::Open>, SessionError> {
    let user = login.user().map_err(SessionError::Pam)?;
    // Looked up before the session is opened: for uid 0 nothing is opened at all.
    let account = account_of(accounts, &user).map_err(SessionError::Account)?;
    describe(&mut login, session, seat)?;
    let login = login.open().map_err(SessionError::Pam)?;
    let from_pam = login.env().map_err(SessionError::Pam)?;
    let environment = Environment::new(&user, &account, session, &from_pam);
    Ok(Opened {
        login,
        user,
        environment,
    })
}

/// Tells PAM what kind of session this is: `pam_systemd` registers it from these.
fn describe<L: AuthorizedLogin>(
    login: &mut L,
    session: &Session,
    seat: &Seat,
) -> Result<(), SessionError> {
    let tty = TtyName::new(&format!("tty{}", seat.vt)).map_err(SessionError::Value)?;
    login.set_tty(&tty).map_err(SessionError::Pam)?;
    let mut variables = session.env();
    variables.extend([
        "XDG_SESSION_CLASS=user".to_owned(),
        format!("XDG_SEAT={}", seat.name),
        format!("XDG_VTNR={}", seat.vt),
    ]);
    for variable in &variables {
        let (name, value) = variable.split_once('=').unwrap_or((variable, ""));
        let name = EnvName::new(name).map_err(SessionError::Value)?;
        let value = EnvValue::new(value).map_err(SessionError::Value)?;
        login.set_env(&name, &value).map_err(SessionError::Pam)?;
    }
    Ok(())
}

fn tell_failure<S: Read + Write>(greeter: &Greeter<S>, error: &SessionError) {
    let reason = match error {
        SessionError::Account(AccountError::Root) => Reason::AccountDenied,
        _ => Reason::Unavailable,
    };
    // A greeter that cannot be told is one that is gone: the error is already being returned.
    let _ = greeter.send(&Event::Failed(reason));
}

/// Says the session starts and waits for the greeter to hang up: until then the screen is its
/// compositor's. Only the end of the stream will do; a time out or a message means it stayed.
fn hand_over<S: Read + Write>(greeter: &Greeter<S>) -> Result<(), SessionError> {
    greeter
        .send(&Event::Started)
        .map_err(SessionError::Greeter)?;
    match greeter.receive() {
        Err(ProtocolError::Io(error)) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(()),
        Err(error) => Err(SessionError::Greeter(error)),
        Ok(_) => Err(SessionError::Greeter(ProtocolError::Malformed(
            "a message after the session was started",
        ))),
    }
}

#[cfg(test)]
mod tests;
