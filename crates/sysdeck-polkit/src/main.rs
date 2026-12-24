//! `sysdeck-polkit`: the polkit agent of a session of `sysdeck-wm`, which starts it. When a
//! program needs a password for something privileged, it shows the window of sysdeck for it.
//! The password goes to polkit's own helper (see `sysdeck-auth`); nothing here is privileged.

#![forbid(unsafe_code)]

mod paint;
mod screen;

use std::process::ExitCode;

use sysdeck_core::locale::resolve_locale;

rust_i18n::i18n!("locales", fallback = "en-US");

fn main() -> ExitCode {
    sysdeck_cli::plain_or_exit(
        "sysdeck-polkit",
        "The password window of the sysdeck window manager.",
    );
    sysdeck_core::hardening::keep_memory_private("sysdeck-polkit");
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    match screen::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-polkit: {error}");
            ExitCode::FAILURE
        }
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
