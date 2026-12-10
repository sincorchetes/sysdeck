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

use rustix::process::{DumpableBehavior, Resource, Rlimit, set_dumpable_behavior, setrlimit};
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
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-lock: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    keep_the_password_in();
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    screen::run(owner()?)
}

/// No core file and no debugger gets to what is typed.
fn keep_the_password_in() {
    let none = Rlimit {
        current: Some(0),
        maximum: Some(0),
    };
    // Locking matters more: if the system refuses, it is said and the screen is still locked.
    if let Err(error) = setrlimit(Resource::Core, none) {
        eprintln!("sysdeck-lock: could not turn core files off: {error}");
    }
    if let Err(error) = set_dumpable_behavior(DumpableBehavior::NotDumpable) {
        eprintln!("sysdeck-lock: could not refuse a debugger: {error}");
    }
}

/// The user who runs this, never one named by the environment.
fn owner() -> Result<Owner, Box<dyn Error>> {
    // Another service only to try it where ours is not installed. Whoever can set this can
    // as well choose which locker runs.
    let service = env::var("SYSDECK_LOCK_PAM_SERVICE").unwrap_or_else(|_| SERVICE.into());
    let service = Service::new(&service).map_err(|_| "that is not a name of a PAM service")?;
    // Without its file PAM would refuse every password, and nobody could unlock.
    if !has_file(&service, &["/etc/pam.d", "/usr/lib/pam.d"]) {
        let name = service.as_str();
        return Err(format!("no PAM service named {name}: the screen is not locked").into());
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
