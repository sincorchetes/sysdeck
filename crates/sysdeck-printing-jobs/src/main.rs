//! `sysdeck-printing-jobs`: a box over the screen of `sysdeck-wm` that lists the print jobs of the
//! user in four groups (failed, printing, waiting, done) and cancels, holds, releases or prints
//! again the one that is chosen. The left click of the printer icon of the bar opens it. It is
//! a client of `sysdeck-printingd` only: the session bus, no system bus and no socket of CUPS.

#![forbid(unsafe_code)]

mod bus;
mod row;
mod window;
mod words;

use std::{
    error::Error,
    process::ExitCode,
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

use sysdeck_core::{locale::resolve_locale, printing_service};
use sysdeck_overlay::{Sender, channel};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use crate::window::{Act, Event, Window};

rust_i18n::i18n!("locales", fallback = "en-US");

fn main() -> ExitCode {
    sysdeck_cli::plain_or_exit(
        "sysdeck-printing-jobs",
        "The window with the print jobs of the user.",
    );
    // The memory is made private on the bus thread, after the service has told this program.
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-printing-jobs: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let (tell, events) = channel();
    let (acts, wanted) = unbounded_channel();
    listen(tell, wanted);
    sysdeck_overlay::run(Window::new(acts, epoch_seconds), events)
}

fn epoch_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The bus, on a thread of its own. When it is done, so is the program: the box is only there to
/// look and choose.
fn listen(tell: Sender<Event>, mut wanted: UnboundedReceiver<Act>) {
    thread::spawn(move || {
        let served = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|error| error.to_string())
            .map(|runtime| {
                runtime.block_on(async {
                    match zbus::Connection::session().await {
                        Ok(session) => {
                            let tell = |event| {
                                let _ = tell.send(event);
                            };
                            let runtime = printing_service::runtime();
                            bus::open(&session, runtime, &tell, &mut wanted).await;
                        }
                        Err(_) => {
                            eprintln!("sysdeck-printing-jobs: there is no session bus");
                            let _ = tell.send(Event::Missing);
                            while let Some(act) = wanted.recv().await {
                                if act == Act::Quit {
                                    break;
                                }
                            }
                        }
                    }
                });
            });
        if let Err(error) = served {
            eprintln!("sysdeck-printing-jobs: {error}");
        }
        std::process::exit(0);
    });
}

#[cfg(test)]
mod tests {
    use sysdeck_testutil::assert_same_keys;

    #[test]
    fn the_clock_gives_a_time_after_2020() {
        assert!(super::epoch_seconds() > 1_577_836_800);
    }

    #[test]
    fn the_box_is_a_program_that_may_ask_the_printing_service() {
        assert!(sysdeck_printingd::owners::OWNERS.contains(&env!("CARGO_PKG_NAME")));
    }

    #[test]
    fn every_word_is_in_every_language() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
