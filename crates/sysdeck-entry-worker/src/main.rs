//! `sysdeck-entry-worker SEAT VT`, with the connection of the greeter as its input. The
//! supervisor runs it as root, one for each connection, with a clean environment; what it writes
//! on its error output goes to the journal.
#![forbid(unsafe_code)]
// What can panic or wrap is refused when the program is built, not found when it runs (L11 of
// `docs/design/security-audit.md`). The tests may.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

use std::{
    error::Error,
    fs::File,
    io,
    os::{fd::AsFd, unix::net::UnixStream},
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};

use sysdeck_entry::catalog::{Catalog, Trust, default_dirs};
use sysdeck_entry_worker::{
    AfterGreeter, Audited, HandOver, HelperLauncher, KeyringLogin, LOGGED_IN_THEN_FAILED,
    NOBODY_LOGGED_IN, SWITCH, Seat, SessionError, SystemAccounts, SystemPam, ThisProcess, enabled,
    ending::{Ending, System, watch},
    harden, note, run_session, serve,
};
use sysdeck_pam::Service;

const PAM_SERVICE: &str = "sysdeck-entry";
const HELPER: &str = "sysdeck-session-exec";
/// Gives the password of the login to the keyring of the user, if the administrator asked for it.
const KEYRING_HELPER: &str = "sysdeck-keyring-login";
/// By its full path: the worker has no `PATH`. Where it is not in `/usr/bin` (NixOS), the build
/// says where.
const SYSTEMCTL: &str = match option_env!("SYSDECK_SYSTEMCTL") {
    Some(path) => path,
    None => "/usr/bin/systemctl",
};
/// How long the greeter has to leave once it is told the session starts.
const LEAVE_WITHIN: Duration = Duration::from_secs(10);

fn main() -> ExitCode {
    let words = match sysdeck_entry_worker::cli::from_env() {
        Ok(words) => words,
        Err(code) => return ExitCode::from(code),
    };
    match run(words) {
        Ok(Ended::LoggedIn) => ExitCode::SUCCESS,
        // Not a failure: the supervisor is told so that it can make the next ones wait.
        Ok(Ended::Nobody) => ExitCode::from(NOBODY_LOGGED_IN),
        // Not a crash of the greeter, which was told to leave: the supervisor starts it again.
        Ok(Ended::LoggedInThenFailed) => ExitCode::from(LOGGED_IN_THEN_FAILED),
        Err(error) => {
            log(&error.to_string());
            ExitCode::FAILURE
        }
    }
}

/// How the conversation of this worker ended.
enum Ended {
    /// Somebody logged in, and their session is over.
    LoggedIn,
    /// Somebody logged in, and their session failed once the greeter had left.
    LoggedInThenFailed,
    Nobody,
}

fn run(words: Vec<String>) -> Result<Ended, Box<dyn Error>> {
    let seat = Seat::from_args(words.into_iter())
        .ok_or("usage: sysdeck-entry-worker SEAT VT, with the greeter's socket as input")?;
    // Before a byte of the greeter is read.
    let core_limit = harden(&mut ThisProcess)?;
    let _seat = hold_seat()?;
    let greeter = take_input()?;
    // Told to end from here on, the worker ends what it has in hand and closes PAM as always.
    let ending = Ending::new(System::new(greeter.try_clone()?));
    watch(ending.clone())?;
    let catalog = catalog();
    let mut keyring = keyring_login()?;
    let mut pam = Audited::new(SystemPam::new(Service::new(PAM_SERVICE)?), io::stderr());
    let Some(ready) = serve(greeter.try_clone()?, &mut pam, &catalog, keyring.is_some())? else {
        log("the connection ended with nobody logged in");
        return Ok(Ended::Nobody);
    };
    core_limit.restore(&mut ThisProcess)?;
    greeter.set_read_timeout(Some(LEAVE_WITHIN))?;
    log(&format!("starting the session {}", ready.session.id));
    let session = HelperLauncher::new(helper()?).telling(ending);
    let mut launcher = AfterGreeter::new(session, SYSTEMCTL);
    let keyring = keyring.as_mut().map(|keyring| keyring as &mut dyn HandOver);
    match run_session(ready, &seat, &SystemAccounts, &mut launcher, keyring) {
        Ok(status) => {
            log(&format!("the session ended: {status}"));
            Ok(Ended::LoggedIn)
        }
        Err(error @ SessionError::AfterGreeter(_)) => {
            log(&error.to_string());
            Ok(Ended::LoggedInThenFailed)
        }
        Err(error) => Err(error.into()),
    }
}

/// Locks the file the supervisor names, for as long as this process lives: a supervisor that is
/// restarted waits for it and does not put the greeter over a running session. The session does
/// not inherit it (it is closed on exec).
fn hold_seat() -> io::Result<Option<File>> {
    let Some(path) = std::env::var_os("SYSDECK_SEAT_LOCK") else {
        return Ok(None);
    };
    let file = File::options().create(true).append(true).open(path)?;
    file.lock()?;
    Ok(Some(file))
}

fn log(line: &str) {
    note(&mut io::stderr(), line);
}

/// The socket given as input, which is then `/dev/null`: nothing that a module of PAM runs can
/// talk to the greeter through it.
fn take_input() -> io::Result<UnixStream> {
    let socket = UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?);
    rustix::stdio::dup2_stdin(File::open("/dev/null")?)?;
    Ok(socket)
}

fn catalog() -> Catalog {
    let locale = std::env::var("LANG").unwrap_or_default();
    let catalog = Catalog::load(&default_dirs(), &locale, &Trust::root());
    for distrust in catalog.rejected() {
        log(&format!(
            "left out, not to be trusted: {} ({:?})",
            distrust.path.display(),
            distrust.why
        ));
    }
    catalog
}

/// The way to hand the password of the login to the keyring, if the administrator turned it on
/// (see `sysdeck_entry_worker::enabled`) and the helper is installed. Off by default: without
/// the file of the administrator the password is not kept at all.
fn keyring_login() -> io::Result<Option<KeyringLogin>> {
    if !enabled(std::path::Path::new(SWITCH), 0) {
        return Ok(None);
    }
    let helper = std::env::current_exe()?.with_file_name(KEYRING_HELPER);
    if !helper.is_file() {
        log(
            "the keyring of the user is not opened with the password of the login: its helper is not installed",
        );
        return Ok(None);
    }
    Ok(Some(KeyringLogin::new(self::helper()?, helper)))
}

/// The helper is installed beside the worker.
fn helper() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(HELPER))
}
