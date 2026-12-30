//! The door of a service, open: what comes to it is let in or not on a thread of its own for
//! each connection, at most [`MOST_ENTERING`] at once, and what came in is handed to the service
//! with a turn of [`MOST_INSIDE`] that it holds for as long as it serves the connection. A
//! connection past either is closed at once, and the journal says so.

use std::{
    os::unix::net::{UnixListener, UnixStream},
    sync::Arc,
    thread,
};

use tokio::sync::mpsc;

use super::{HANDSHAKE, MOST_ENTERING, MOST_INSIDE, Role, Turn, Turns, enter};
use crate::Probe;

/// A connection that came in: who it is, its socket, and the turn it holds among those inside.
pub struct Entered {
    pub role: Role,
    pub stream: UnixStream,
    pub turn: Turn,
}

/// The probes that tell the programs of each role; a role with none is not let in.
#[derive(Clone, Default)]
pub struct Probes {
    pub owner: Option<Arc<Probe>>,
    pub prompter: Option<Arc<Probe>>,
}

impl Probes {
    fn of(&self, role: Role) -> Option<&Probe> {
        match role {
            Role::Owner => self.owner.as_deref(),
            Role::Prompter => self.prompter.as_deref(),
        }
    }
}

/// Opens the door on `listener`: what comes in is sent to the receiver, which the service reads.
/// `name` is the service, for the journal.
pub fn listen(
    listener: UnixListener,
    probes: Probes,
    name: &'static str,
) -> mpsc::Receiver<Entered> {
    let (tell, told) = mpsc::channel(MOST_INSIDE);
    let entering = Turns::new(MOST_ENTERING);
    let inside = Turns::new(MOST_INSIDE);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                continue;
            };
            let Some(entering) = entering.take() else {
                eprintln!("{name}: a connection to the door is closed: too many are coming in");
                continue;
            };
            let (probes, inside, tell) = (probes.clone(), inside.clone(), tell.clone());
            thread::spawn(move || {
                let _entering = entering;
                welcome(stream, &probes, &inside, &tell, name);
            });
        }
    });
    told
}

fn welcome(
    stream: UnixStream,
    probes: &Probes,
    inside: &Turns,
    tell: &mpsc::Sender<Entered>,
    name: &str,
) {
    match enter(stream, HANDSHAKE, |role| probes.of(role)) {
        Ok((role, stream)) => {
            let Some(turn) = inside.take() else {
                eprintln!("{name}: a connection to the door is closed: too many are inside");
                return;
            };
            let _ = tell.blocking_send(Entered { role, stream, turn });
        }
        Err(refused) => eprintln!(
            "{name}: a connection to the door is not let in: {}",
            refused.0
        ),
    }
}
