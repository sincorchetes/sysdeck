//! `sysdeck-bar`: the bar of `sysdeck-wm`, started by it. Workspaces on the left, which a click
//! shows, and the battery, the day and the time on the right.

#![forbid(unsafe_code)]

mod battery;
mod capturing;
mod indicators;
mod menu;
mod picture;
mod playing;
mod screen;
mod status;
mod tray;
mod workspaces;

use std::process::ExitCode;

use sysdeck_core::locale::resolve_locale;

rust_i18n::i18n!("locales", fallback = "en-US");

fn main() -> ExitCode {
    sysdeck_cli::plain_or_exit(
        "sysdeck-bar",
        "The status bar of the sysdeck window manager.",
    );
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    match screen::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-bar: {error}");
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
