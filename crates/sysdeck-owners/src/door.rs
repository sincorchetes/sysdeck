//! The door of a service: a socket of its own through which its owners (and the prompter of the
//! keyring) reach it, instead of a connection of the bus that names only the process that opened
//! it (N-01; `docs/design/keyring.md`, "The door"). A connection comes in after a handshake in which
//! the kernel says which process wrote each frame, and the probe looks at that process before and
//! after the one frame that proves anything. Every frame is fixed in size.
//!
//! 1. The service, at accept: the uid of the other end must be its own, and a pidfd of that pid is
//!    kept for the whole handshake. It sends `READY`, once it hears the credentials of each frame.
//! 2. The client: `HELLO`, the magic and its role.
//! 3. The service: the frame was written by the process that connected, which has not exited; the
//!    first look of the probe (`looks::at_the_door`) must say it is an owner of that role.
//! 4. The service: `CHALLENGE`, 32 random bytes.
//! 5. The client makes its memory private, if it does, and answers `PROOF`, the same 32 bytes.
//! 6. The service: written by the process that connected, which has not exited, and the same
//!    bytes; the second look must say it is an owner still, or that its memory is private now and
//!    nothing traces it. Then `OK`, and the socket is the client's for good.

use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

mod enter;
pub mod host;
mod listen;
pub mod place;

pub use enter::{Refused, enter};
pub use listen::{Entered, Probes, listen};
pub use place::Place;

/// The service says it hears the client.
pub(crate) const READY: [u8; 1] = [0xd0];
/// What starts `HELLO`: the name of the protocol and its version.
pub(crate) const MAGIC: [u8; 6] = *b"SDKD1\0";
pub(crate) const HELLO_LEN: usize = 8;
pub(crate) const CHALLENGE_LEN: usize = 32;
/// The client is let in.
pub(crate) const OK: [u8; 1] = [0xd1];
/// How long the whole handshake may take.
pub const HANDSHAKE: Duration = Duration::from_secs(10);
/// How many handshakes may be under way at once.
pub const MOST_ENTERING: usize = 8;
/// How many connections that came in may be open at once.
pub const MOST_INSIDE: usize = 32;

/// Who comes to the door.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// An owner of the service.
    Owner,
    /// The window that asks the user, for the keyring.
    Prompter,
}

impl Role {
    fn byte(self) -> u8 {
        match self {
            Self::Owner => 1,
            Self::Prompter => 2,
        }
    }
}

/// `HELLO` of `role`.
pub(crate) fn hello(role: Role) -> [u8; HELLO_LEN] {
    let mut frame = [0; HELLO_LEN];
    frame[..MAGIC.len()].copy_from_slice(&MAGIC);
    frame[MAGIC.len()] = role.byte();
    frame
}

/// The role of a `HELLO`, or nothing if the frame is not exactly one.
pub(crate) fn role_of(frame: &[u8; HELLO_LEN]) -> Option<Role> {
    if frame[..MAGIC.len()] != MAGIC || frame[HELLO_LEN - 1] != 0 {
        return None;
    }
    [Role::Owner, Role::Prompter]
        .into_iter()
        .find(|role| role.byte() == frame[MAGIC.len()])
}

/// The client's side: knocks at the door at `path` as `role`, and is let in or not. `private` is
/// run between the challenge and the proof: the owner makes its memory private there, after the
/// first look and before the second.
pub fn knock(path: &Path, role: Role, private: impl FnOnce()) -> io::Result<UnixStream> {
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(HANDSHAKE))?;
    stream.set_write_timeout(Some(HANDSHAKE))?;
    expect(&mut stream, &READY)?;
    stream.write_all(&hello(role))?;
    let mut challenge = [0u8; CHALLENGE_LEN];
    stream.read_exact(&mut challenge)?;
    private();
    stream.write_all(&challenge)?;
    expect(&mut stream, &OK)?;
    stream.set_read_timeout(None)?;
    stream.set_write_timeout(None)?;
    Ok(stream)
}

/// The client's side, with D-Bus on top: knocks at the door at `path` (on a thread of its own,
/// since the handshake waits) and speaks D-Bus peer to peer on the socket it was let in with.
/// The service serves its objects on it; there is no bus and no name in between.
pub async fn connection(
    path: &Path,
    role: Role,
    private: impl FnOnce() + Send + 'static,
) -> zbus::Result<zbus::Connection> {
    speak(let_in(path, role, private).await?).await
}

/// The client's side of D-Bus peer to peer on a socket it was let in with.
pub(crate) async fn speak(stream: UnixStream) -> zbus::Result<zbus::Connection> {
    zbus::connection::Builder::unix_stream(stream)
        .p2p()
        .build()
        .await
}

/// [`knock`] on a thread of its own, for a client that puts D-Bus on the socket itself: one that
/// serves objects on it, or looks at who listens first.
pub async fn let_in(
    path: &Path,
    role: Role,
    private: impl FnOnce() + Send + 'static,
) -> zbus::Result<UnixStream> {
    let path = path.to_owned();
    on_a_thread(move || knock(&path, role, private)).await
}

/// Runs `work`, which waits, on a thread of its own, and is waited for with no timer: so it works
/// on any executor, with or without a runtime of tokio.
pub(crate) async fn on_a_thread(
    work: impl FnOnce() -> io::Result<UnixStream> + Send + 'static,
) -> zbus::Result<UnixStream> {
    let (done, knocked) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = done.send(work());
    });
    Ok(knocked
        .await
        .map_err(|_| zbus::Error::Failure("the door was not knocked at".into()))??)
}

/// Who a call that came at the door is, in the journal: it has no name of a bus.
pub const AT_THE_DOOR: &str = "an owner at the door";

/// Who sent a call, for the journal. The bus puts the sender in every message; a call with none
/// came peer to peer, at the door, where the handshake said who it is.
pub fn caller<'a>(header: &'a zbus::message::Header<'_>) -> &'a str {
    header
        .sender()
        .map_or(AT_THE_DOOR, |sender| sender.as_str())
}

/// Reads exactly `frame`, or fails: a door that says something else, or closes, did not let in.
fn expect(stream: &mut UnixStream, frame: &[u8; 1]) -> io::Result<()> {
    let mut got = [0u8; 1];
    stream.read_exact(&mut got)?;
    if got == *frame {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the door did not let in",
        ))
    }
}

/// A count with a most: what is let in holds a turn, and gives it back when it is dropped.
#[derive(Clone)]
pub struct Turns {
    taken: Arc<AtomicUsize>,
    most: usize,
}

/// One turn of [`Turns`], given back when dropped.
pub struct Turn(Arc<AtomicUsize>);

impl Turns {
    pub fn new(most: usize) -> Self {
        Self {
            taken: Arc::new(AtomicUsize::new(0)),
            most,
        }
    }

    /// A turn, or nothing if all are taken.
    pub fn take(&self) -> Option<Turn> {
        let most = self.most;
        self.taken
            .try_update(Ordering::AcqRel, Ordering::Acquire, |taken| {
                (taken < most).then(|| taken.saturating_add(1))
            })
            .ok()
            .map(|_| Turn(Arc::clone(&self.taken)))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests;
