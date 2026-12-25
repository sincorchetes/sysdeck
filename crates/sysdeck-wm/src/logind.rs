//! What logind knows of our session. Its `Lock` signal (`loginctl lock-session`, or
//! `sysdeck-sessiond` when idle or before sleep) locks the screen, and it is told when the
//! screen is locked, which is what is waited for before sleeping. **Its `Unlock` signal is not
//! listened to:** only the password unlocks.
//!
//! The bus is spoken to on threads of its own, so the compositor never waits for it.

use std::env;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use futures_lite::StreamExt;
use futures_lite::future::block_on;
use sysdeck_compositor::reexports::calloop::LoopHandle;
use sysdeck_compositor::reexports::calloop::channel::{self, Sender};

use zbus::{Connection, OwnedObjectPath, Proxy};

use crate::app::App;

const LOGIN: &str = "org.freedesktop.login1";
const SESSION: &str = "org.freedesktop.login1.Session";

/// Where the compositor says whether the screen is locked. Silent with no logind.
#[derive(Default)]
pub struct Hint(Option<mpsc::Sender<bool>>);

impl Hint {
    pub fn set(&self, locked: bool) {
        if let Some(tell) = &self.0 {
            // Only fails with the thread gone, which said why.
            let _ = tell.send(locked);
        }
    }
}

/// Follows the session of `XDG_SESSION_ID`. Only for the bare screen: nested, that session is
/// the one of the host.
pub fn follow(events: &LoopHandle<'static, App>) -> Hint {
    let Ok(id) = env::var("XDG_SESSION_ID") else {
        eprintln!("sysdeck-wm: no session of logind: it cannot ask us to lock");
        return Hint::default();
    };
    let (asked, asks) = channel::channel();
    let inserted = events.insert_source(asks, |event, _, app| {
        if let channel::Event::Msg(()) = event {
            app.state.lock_screen();
        }
    });
    if let Err(error) = inserted {
        eprintln!("sysdeck-wm: logind cannot ask us to lock: {error}");
        return Hint::default();
    }
    let (tell, hints) = mpsc::channel();
    thread::spawn(move || {
        if let Err(error) = block_on(serve(&id, asked, &hints)) {
            eprintln!("sysdeck-wm: logind: {error}");
        }
    });
    Hint(Some(tell))
}

/// Waits here for what is to be said; the signal is listened to on a second thread.
async fn serve(id: &str, asked: Sender<()>, hints: &Receiver<bool>) -> zbus::Result<()> {
    let bus = Connection::system().await?;
    let manager = Proxy::new(
        &bus,
        LOGIN,
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await?;
    let path: OwnedObjectPath = manager.call("GetSession", &(id,)).await?;
    let session: Proxy<'_> = Proxy::new(&bus, LOGIN, path, SESSION).await?;
    let mut locks = session.receive_signal("Lock").await?;
    thread::spawn(move || {
        block_on(async {
            while locks.next().await.is_some() {
                if asked.send(()).is_err() {
                    break;
                }
            }
        });
    });
    // Whatever was left there by a compositor that stopped while locked.
    say(&session, false).await;
    for locked in hints {
        say(&session, locked).await;
    }
    Ok(())
}

async fn say(session: &Proxy<'_>, locked: bool) {
    if let Err(error) = session.call_method("SetLockedHint", &(locked,)).await {
        eprintln!("sysdeck-wm: logind was not told of the lock: {error}");
    }
}
