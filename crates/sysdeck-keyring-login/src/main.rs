//! `sysdeck-keyring-login`: run as the user by the login manager, with the password of the login
//! on its input. See the library for what it does and does not.

#![forbid(unsafe_code)]

use std::{
    io::{self, IsTerminal},
    path::PathBuf,
    process::ExitCode,
};

use sysdeck_core::{hardening::keep_memory_private, keyring::vault_folder};
use sysdeck_keyring_login::{Plan, WAIT_FOR_THE_BUS, address_of, hand_over, input::read_password};

fn variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

fn main() -> ExitCode {
    keep_memory_private("sysdeck-keyring-login");
    // The password is on the input, written by the login manager: never typed here.
    if io::stdin().is_terminal() {
        eprintln!("sysdeck-keyring-login: the password comes on the input, not from a terminal");
        return ExitCode::FAILURE;
    }
    let password = match read_password(io::stdin().lock()) {
        Ok(password) => password,
        Err(why) => {
            eprintln!("sysdeck-keyring-login: no password was given ({why:?})");
            return ExitCode::FAILURE;
        }
    };
    let plan = Plan {
        folder: vault_folder(None, variable("XDG_STATE_HOME"), variable("HOME")),
        address: address_of(variable("XDG_RUNTIME_DIR")),
        wait: WAIT_FOR_THE_BUS,
    };
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        eprintln!("sysdeck-keyring-login: no runtime");
        return ExitCode::FAILURE;
    };
    let outcome = runtime.block_on(hand_over(&password, &plan));
    eprintln!("sysdeck-keyring-login: {}", outcome.say());
    if outcome.is_fine() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
