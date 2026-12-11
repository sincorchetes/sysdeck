//! `sysdeck-polkit`: the polkit agent of a session of `sysdeck-wm`, which starts it. When a
//! program needs a password for something privileged, it shows the window of sysdeck for it.
//! The password goes to polkit's own helper (see `sysdeck-auth`); nothing here is privileged.

#![forbid(unsafe_code)]

mod paint;
mod screen;

use std::process::ExitCode;

use rustix::process::{DumpableBehavior, Resource, Rlimit, set_dumpable_behavior, setrlimit};
use sysdeck_core::locale::resolve_locale;

rust_i18n::i18n!("locales", fallback = "en-US");

fn main() -> ExitCode {
    keep_the_password_in();
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    match screen::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-polkit: {error}");
            ExitCode::FAILURE
        }
    }
}

/// No core file and no debugger gets to what is typed.
fn keep_the_password_in() {
    let none = Rlimit {
        current: Some(0),
        maximum: Some(0),
    };
    if let Err(error) = setrlimit(Resource::Core, none) {
        eprintln!("sysdeck-polkit: could not turn core files off: {error}");
    }
    if let Err(error) = set_dumpable_behavior(DumpableBehavior::NotDumpable) {
        eprintln!("sysdeck-polkit: could not refuse a debugger: {error}");
    }
}

#[cfg(test)]
mod tests {
    use sysdeck_testutil::assert_same_keys;

    #[test]
    fn every_word_is_in_every_language() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
