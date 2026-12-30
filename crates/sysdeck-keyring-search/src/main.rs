//! `sysdeck-keyring-search`: a box over the screen of `sysdeck-wm` in which to type a few words,
//! find an entry of the keyring and copy its password (or its user) to the clipboard, which
//! clears itself after 30 seconds. Bind it to a key (`bind mod+p exec sysdeck-keyring-search`).
//! It is one of the programs that may call the keyring, and holds no secret but the one it copies.

#![forbid(unsafe_code)]

mod bus;
mod entry;
mod search;
mod words;

use std::{error::Error, process::ExitCode, thread};

use sysdeck_core::locale::resolve_locale;
use sysdeck_overlay::{Sender, channel};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use crate::search::{Act, Event, Search};

rust_i18n::i18n!("locales", fallback = "en-US");

fn main() -> ExitCode {
    sysdeck_cli::plain_or_exit(
        "sysdeck-keyring-search",
        "A box to find a password of the keyring and copy it.",
    );
    // The memory is made private on the bus thread, after the keyring has told this program.
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-keyring-search: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let (tell, events) = channel();
    let (acts, wanted) = unbounded_channel();
    listen(tell, wanted);
    sysdeck_overlay::run(Search::new(acts), events)
}

/// The bus, on a thread of its own. When it is done, so is the program: the box is only there to
/// choose, and the copy it made is gone from the clipboard.
fn listen(tell: Sender<Event>, wanted: UnboundedReceiver<Act>) {
    thread::spawn(move || {
        let served = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|error| error.to_string())
            .map(|runtime| runtime.block_on(serve(tell, wanted)));
        if let Err(error) = served {
            eprintln!("sysdeck-keyring-search: {error}");
        }
        std::process::exit(0);
    });
}

async fn serve(tell: Sender<Event>, mut wanted: UnboundedReceiver<Act>) {
    let Ok(session) = zbus::Connection::session().await else {
        eprintln!("sysdeck-keyring-search: there is no session bus");
        return;
    };
    let Some(runtime) = sysdeck_core::keyring::door::runtime() else {
        eprintln!("sysdeck-keyring-search: the session has no runtime folder");
        return;
    };
    match bus::open(&session, &runtime, bus::go_private).await {
        Err(fail) => {
            let _ = tell.send(Event::Failed(fail));
            // The reason stays on the screen until the user closes it.
            while let Some(act) = wanted.recv().await {
                if act == Act::Quit {
                    break;
                }
            }
        }
        Ok((keyring, entries)) => {
            let _ = tell.send(Event::Entries(entries));
            if let Err(fail) = bus::act(&keyring, &mut wanted).await {
                eprintln!("sysdeck-keyring-search: it could not copy ({fail:?})");
            }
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
