//! `sysdeck-keyring-prompt`: the window in which the keyring asks for its password. The bus
//! starts it when the keyring needs to ask; it comes in at the door of the keyring, shows a box
//! over the screen of `sysdeck-wm`, gives back what was typed, and has no way to read the vault.

#![forbid(unsafe_code)]

mod ask;
mod door;
mod serve;
mod words;

#[cfg(test)]
mod allow_tests;

use std::{error::Error, process::ExitCode, thread};

use futures_util::StreamExt;
use sysdeck_core::{
    hardening::keep_memory_private,
    keyring::{door as place, prompt::NAME},
    locale::resolve_locale,
};
use sysdeck_overlay::channel;
use tokio::runtime::Runtime;
use zbus::Connection;

use crate::ask::Asking;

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
    let (tell, questions) = channel();
    let prompter = serve::prompter(move |question| tell.send(question).is_ok());
    let (session, inside) = runtime.block_on(async {
        let session = sysdeck_serving::session().await?;
        // The bus started this window for its name, which is all the name is for: nothing is
        // served on the bus, and the keyring asks only at its door.
        session.request_name(NAME).await?;
        let folder = place::runtime().ok_or("the session says no runtime folder")?;
        // The memory is made private between the two looks of the door, before any question.
        let inside = door::come_in(&session, &folder, prompter, || {
            keep_memory_private("sysdeck-keyring-prompt")
        })
        .await?;
        Ok::<_, Box<dyn Error>>((session, inside))
    })?;
    listen(runtime, session, inside);
    sysdeck_overlay::run(Asking::default(), questions)
}

/// The connection to the door, on a thread of its own: what the keyring asks comes to the
/// screen. When the keyring hangs up the prompter is let go, the channel closes, and the box
/// with it.
fn listen(runtime: Runtime, session: Connection, inside: Connection) {
    thread::spawn(move || {
        runtime.block_on(async {
            let mut messages = zbus::MessageStream::from(&inside);
            while messages.next().await.is_some() {}
        });
        drop((inside, session));
    });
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
