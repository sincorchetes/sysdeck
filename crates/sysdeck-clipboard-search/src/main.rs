//! `sysdeck-clipboard-search`: a box over the screen of `sysdeck-wm` in which to type a few words,
//! find an entry of the clipboard history and put it back on the clipboard. The left click of
//! the clipboard icon of the bar opens it; it can also be bound to a key. It is one of the
//! programs that may call the history, and holds nothing of it but the labels it shows.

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
        "sysdeck-clipboard-search",
        "A box to find an entry of the clipboard history and put it back.",
    );
    // The memory is made private on the bus thread, after the clipboard has told this program.
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-clipboard-search: {error}");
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
/// choose, and the service holds what was put back.
fn listen(tell: Sender<Event>, wanted: UnboundedReceiver<Act>) {
    thread::spawn(move || {
        let served = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|error| error.to_string())
            .map(|runtime| runtime.block_on(serve(tell, wanted)));
        if let Err(error) = served {
            eprintln!("sysdeck-clipboard-search: {error}");
        }
        std::process::exit(0);
    });
}

async fn serve(tell: Sender<Event>, mut wanted: UnboundedReceiver<Act>) {
    let Ok(session) = zbus::Connection::session().await else {
        eprintln!("sysdeck-clipboard-search: there is no session bus");
        return;
    };
    let opened = match bus::come_in(&session).await {
        Ok(history) => bus::open(&history).await,
        Err(error) => {
            eprintln!("sysdeck-clipboard-search: the history did not let the box in: {error}");
            None
        }
    };
    match opened {
        None => {
            let _ = tell.send(Event::Failed);
            // The reason stays on the screen until the user closes it.
            while let Some(act) = wanted.recv().await {
                if act == Act::Quit {
                    break;
                }
            }
        }
        Some((history, entries)) => {
            let _ = tell.send(Event::Entries(entries));
            if !bus::act(&history, &mut wanted).await {
                eprintln!("sysdeck-clipboard-search: it could not put the entry back");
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
