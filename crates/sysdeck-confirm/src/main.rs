//! `sysdeck-confirm`: the box in which the user says whether a recording that a program asked the
//! window manager for may start (`docs/design/screencast.md`). `sysdeck-wm` starts it with one
//! word that says what was asked, and reads the answer from its standard output, a socket that
//! only this program holds: one byte, `y` or `n`. A box that ends any other way is a no.

#![forbid(unsafe_code)]

mod asking;
mod cli;
mod words;

use std::process::ExitCode;

use sysdeck_core::locale::resolve_locale;
use sysdeck_overlay::channel;

use crate::asking::Asking;

rust_i18n::i18n!("locales", fallback = "en-US");

fn main() -> ExitCode {
    let asked = match cli::from_env() {
        Ok(asked) => asked,
        Err(code) => return ExitCode::from(code),
    };
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    // The box holds the sender: when the answer is given it lets go of it, and the screen ends.
    let (open, closed) = channel::<()>();
    // The screen draws when it is told that something changed, and this box has something to
    // show from the start: it is told once, before anything else, or the box would never be
    // drawn (seen in `nix/tests/wm-indicators.nix`).
    let _ = open.send(());
    let asking = Asking::new(asked, std::io::stdout(), open);
    match sysdeck_overlay::run(asking, closed) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-confirm: {error}");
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
