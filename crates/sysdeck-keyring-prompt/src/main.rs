//! `sysdeck-keyring-prompt`: the window in which the keyring asks for its password. The bus
//! starts it when the keyring needs to ask; it shows a box over the screen of `sysdeck-wm`,
//! gives back what was typed, and has no way to read the vault.

#![forbid(unsafe_code)]

mod ask;
mod hello;
mod serve;
mod words;

#[cfg(test)]
mod allow_tests;

use std::{error::Error, process::ExitCode, thread};

use sysdeck_core::{hardening::keep_memory_private, locale::resolve_locale};
use sysdeck_overlay::{Sender, channel};
use tokio::runtime::Runtime;
use zbus::Connection;

use crate::{
    ask::{Asking, Question},
    hello::Keyring,
};

rust_i18n::i18n!("locales", fallback = "en-US");

fn main() -> ExitCode {
    sysdeck_cli::plain_or_exit(
        "sysdeck-keyring-prompt",
        "The window of the keyring that asks for a password.",
    );
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-keyring-prompt: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()?;
    // The keyring is told that this is its prompter while the file it runs can still be read;
    // the memory is made private right after, before any question is taken.
    let (session, keyring) = runtime.block_on(async {
        let session = zbus::Connection::session().await?;
        let keyring = hello::say(&session).await;
        zbus::Result::Ok((session, keyring))
    })?;
    keep_memory_private("sysdeck-keyring-prompt");
    if keyring == Keyring::NotRunning {
        return Err("the keyring is not running: there is nobody to ask for".into());
    }
    let (tell, questions) = channel();
    listen(runtime, session, tell);
    sysdeck_overlay::run(Asking::default(), questions)
}

/// The bus, on a thread of its own: what the keyring asks comes to the screen. The channel
/// closes if the bus goes, and the box with it.
fn listen(runtime: Runtime, session: Connection, tell: Sender<Question>) {
    thread::spawn(move || {
        if let Err(error) = runtime.block_on(serve_forever(session, tell)) {
            eprintln!("sysdeck-keyring-prompt: {error}");
        }
    });
}

async fn serve_forever(session: Connection, tell: Sender<Question>) -> Result<(), String> {
    serve::serve(&session, move |question| tell.send(question).is_ok())
        .await
        .map_err(|error| error.to_string())?;
    std::future::pending::<()>().await;
    Ok(())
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
