//! `sysdeck-entryd [VT]`: run as root by its unit, which gives it `/run/sysdeck`. See the
//! library for what it does.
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
    path::Path,
    process::ExitCode,
    time::{Duration, Instant},
};

use nix::unistd::User;
use sysdeck_entryd::{Host, Limit, SYSTEMCTL, SystemHost, Watch, arrives, bind, handle};

const SOCKET: &str = "/run/sysdeck/entry.sock";
const SEAT_LOCK: &str = "/run/sysdeck/seat0.lock";
const GREETER_USER: &str = "sysdeck-greeter";
const WORKER: &str = "sysdeck-entry-worker";
/// Conversations a minute, each of at most three attempts.
const CONVERSATIONS: usize = 10;
/// How often, with nothing connected, the greeter is looked at.
const LOOK_EVERY: Duration = Duration::from_secs(5);

fn main() -> ExitCode {
    let vt = match sysdeck_entryd::cli::from_env() {
        Ok(vt) => vt,
        Err(code) => return ExitCode::from(code),
    };
    match run(vt) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-entryd: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(vt: u32) -> Result<(), Box<dyn Error>> {
    let greeter = User::from_name(GREETER_USER)?
        .ok_or("the user sysdeck-greeter does not exist")?
        .uid
        .as_raw();
    wait_for_the_seat(Path::new(SEAT_LOCK))?;
    let listener = bind(Path::new(SOCKET), greeter)?;
    let mut host = SystemHost {
        worker: std::env::current_exe()?.with_file_name(WORKER),
        systemctl: SYSTEMCTL.into(),
        seat: "seat0".into(),
        vt,
        lang: std::env::var_os("LANG").unwrap_or_default(),
        data_dirs: std::env::var_os("XDG_DATA_DIRS"),
        lock: SEAT_LOCK.into(),
    };
    host.start_greeter()?;
    let mut limit = Limit::new(CONVERSATIONS, Duration::from_secs(60));
    let mut watch = Watch::default();
    loop {
        if arrives(&listener, LOOK_EVERY)? {
            let (connection, _) = listener.accept()?;
            let ended = handle(
                &mut host,
                &mut limit,
                greeter,
                connection,
                &mut io::stderr(),
            );
            watch.ended(ended);
        }
        // Also right after a connection, so the screen is back as soon as a session ends.
        watch.look(&mut host, Instant::now(), &mut io::stderr());
    }
}

/// After a restart of this service a session may still be running, with its worker: the greeter
/// must not take the screen from it. Returns when no worker holds the lock.
fn wait_for_the_seat(lock: &Path) -> io::Result<()> {
    // Released as the file is closed, right away.
    File::options().create(true).append(true).open(lock)?.lock()
}
