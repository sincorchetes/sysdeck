//! `sysdeck-lock`: locks the screen with `ext-session-lock` until PAM accepts the password of
//! the user who runs it (`docs/design/lock.md`).

#![forbid(unsafe_code)]

mod auth;
mod picture;
mod prompt;
mod screen;
mod seat;

use std::env;
use std::error::Error;
use std::path::Path;
use std::process::ExitCode;

use sysdeck_core::locale::resolve_locale;
use sysdeck_pam::{Service, UserName};

rust_i18n::i18n!("locales", fallback = "en-US");

const SERVICE: &str = "sysdeck-lock";

/// Who is to unlock, and through which PAM service.
pub struct Owner {
    pub service: Service,
    pub user: UserName,
}

fn main() -> ExitCode {
    sysdeck_cli::plain_or_exit(
        "sysdeck-lock",
        "The lock screen of the sysdeck window manager.",
    );
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-lock: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    sysdeck_core::hardening::keep_memory_private("sysdeck-lock");
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    screen::run(owner()?)
}

/// The user who runs this, never one named by the environment.
fn owner() -> Result<Owner, Box<dyn Error>> {
    // Another service only to try it where ours is not installed. Whoever can set this can
    // as well choose which locker runs.
    let service = env::var("SYSDECK_LOCK_PAM_SERVICE").unwrap_or_else(|_| SERVICE.into());
    let service = Service::new(&service).map_err(|_| "that is not a name of a PAM service")?;
    // Without its file PAM would refuse every password: a box that asks for one would be a lie.
    // The locker ends, and the compositor, which locked before it started this, keeps the
    // screen locked: the machine is not installed as it should be, and that is told from
    // another terminal, not by leaving the session open.
    if !has_file(&service, &["/etc/pam.d", "/usr/lib/pam.d"]) {
        let name = service.as_str();
        return Err(format!(
            "no PAM service named {name}: no password can be checked, so there is no box to \
             unlock with. The screen stays locked by sysdeck-wm until a locker that can check \
             one starts (the key that locks starts it again)"
        )
        .into());
    }
    let user = nix::unistd::User::from_uid(nix::unistd::getuid())?.ok_or("you have no name")?;
    let user = UserName::new(&user.name).map_err(|_| "your name is not one PAM takes")?;
    Ok(Owner { service, user })
}

fn has_file(service: &Service, folders: &[&str]) -> bool {
    folders
        .iter()
        .any(|folder| Path::new(folder).join(service.as_str()).is_file())
}

#[cfg(test)]
mod tests;
