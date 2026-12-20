//! What the service asks of the class that restores: the snapshots, the entries of a folder, and a
//! restore. A trait, so that the service is tested without one, and the real one over the socket of
//! the class (`docs/design/backups.md`, "Restore").
//!
//! **The connection stays open until the answer is read**: the class takes the end of the connection
//! for the other end giving up, and a client that closed its writing end after the request (as a
//! `socat` does) would cancel what it asked. Nothing here waits for ever: each call has a time, and a
//! class that does not answer is `Unreachable`, which is not an answer of the class.

use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use sysdeck_backup_wire::{
    MAX_SNAPSHOTS_REPLY, MAX_TREE_REPLY, Progress, RESTORE_SOCKET, RestoreCounts, RestoreFailure,
    RestoreRequest, Snapshots, Tree, TreeRequest, decode_progress, decode_reply, decode_snapshots,
    decode_tree,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
    runtime::Handle,
    time::{Instant, timeout, timeout_at},
};

use crate::runs::Unreachable;

/// What a call comes to: the answer of the class, or that there was none.
pub type Answer<T> = Result<Result<T, RestoreFailure>, Unreachable>;

pub trait Restores {
    fn snapshots(&self) -> impl Future<Output = Answer<Snapshots>> + Send;
    fn tree(&self, request: &TreeRequest) -> impl Future<Output = Answer<Tree>> + Send;
    /// `told` hears what the class says it has written, as it says it, before the end.
    fn restore(
        &self,
        request: &RestoreRequest,
        told: Told,
    ) -> impl Future<Output = Answer<RestoreCounts>> + Send;
}

/// Who is told how a restore goes.
pub type Told = Arc<dyn Fn(Progress) + Send + Sync>;

/// A restore says its progress once a second, at most, and lasts at most the time of the unit: this
/// many lines are far more than a class that behaves sends, and a class that sends more is not one.
const MOST_LINES: usize = 100_000;

/// A list is short: the class opens the repository and reads a folder. 30 seconds.
pub const LIST_WAIT: Duration = Duration::from_secs(30);
/// A restore is as long as the unit of the class lets it be (`RuntimeMaxSec=43200`) and five minutes
/// more (a test keeps the two together).
pub const RESTORE_WAIT: Duration = Duration::from_secs(43_500);
/// A reply to a restore is one short line (the counts); this is more than the longest.
const REPLY_LINE: u64 = 2_048;
/// The class that does not even accept the connection is not there.
const CONNECT_WAIT: Duration = Duration::from_secs(10);

#[derive(Clone)]
struct Call {
    socket: PathBuf,
    list_wait: Duration,
    restore_wait: Duration,
    /// The most bytes of a list that is believed; the longest reply that a list may be, which a test makes smaller.
    list_most: Option<usize>,
    last: std::sync::Arc<std::sync::Mutex<Option<Cause>>>,
}

impl Call {
    fn system() -> Self {
        Self::at(RESTORE_SOCKET)
    }

    fn at(socket: impl Into<PathBuf>) -> Self {
        Self {
            socket: socket.into(),
            list_wait: LIST_WAIT,
            restore_wait: RESTORE_WAIT,
            list_most: None,
            last: std::sync::Arc::default(),
        }
    }

    /// How long a call waits for the answer (the tests do not wait for half a minute).
    #[must_use]
    fn with_waits(mut self, list: Duration, restore: Duration) -> Self {
        (self.list_wait, self.restore_wait) = (list, restore);
        self
    }

    /// The most bytes of a list that are taken (the tests make it small, to see the edge).
    #[must_use]
    fn with_list_most(mut self, most: usize) -> Self {
        self.list_most = Some(most);
        self
    }

    /// What was the last thing that kept the class from answering (a test looks at it; the journal has
    /// it too).
    fn last_cause(&self) -> Option<Cause> {
        *self
            .last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Said once in the journal, in the words of a closed list, and remembered: the person is told that
    /// the class is not available, whatever the cause, and who debugs it is told which.
    fn lost(&self, cause: Cause) -> Unreachable {
        eprintln!("the class that restores: {}", cause.words());
        *self
            .last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(cause);
        Unreachable
    }

    /// The request is sent and the connection is **not** closed on this side.
    async fn connect(&self, request: &str) -> Result<UnixStream, Unreachable> {
        let mut stream = timeout(CONNECT_WAIT, UnixStream::connect(&self.socket))
            .await
            .map_err(|_| self.lost(Cause::NoConnection))?
            .map_err(|_| self.lost(Cause::NotListening))?;
        stream
            .write_all(request.as_bytes())
            .await
            .map_err(|_| self.lost(Cause::Closed))?;
        Ok(stream)
    }

    /// Everything the class says until it closes, and not a byte more than `most`.
    async fn whole(&self, request: &str, most: usize) -> Result<String, Unreachable> {
        let stream = self.connect(request).await?;
        let mut said = Vec::new();
        let read = timeout(
            self.list_wait,
            stream
                .take((most as u64).saturating_add(1))
                .read_to_end(&mut said),
        )
        .await;
        read.map_err(|_| self.lost(Cause::TooSlow))?
            .map_err(|_| self.lost(Cause::Broken))?;
        if said.len() > most {
            return Err(self.lost(Cause::TooLong));
        }
        String::from_utf8(said).map_err(|_| self.lost(Cause::NotProtocol))
    }
}

/// Why a call to the class came to nothing. The words go to the journal and never to the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// The connection was not accepted in time.
    NoConnection,
    /// There is nobody at the socket.
    NotListening,
    /// The class closed the connection before it had the request, or before it answered.
    Closed,
    /// The answer did not come in time.
    TooSlow,
    /// The connection failed while the class answered.
    Broken,
    /// The answer is longer than a reply may be.
    TooLong,
    /// The answer is not in the protocol.
    NotProtocol,
}

impl Cause {
    pub fn words(self) -> &'static str {
        match self {
            Self::NoConnection => "did not accept the connection in time",
            Self::NotListening => "is not listening",
            Self::Closed => "closed the connection before it answered",
            Self::TooSlow => "did not answer in time",
            Self::Broken => "lost the connection while it answered",
            Self::TooLong => "answered more than a reply may be",
            Self::NotProtocol => "answered what is not in the protocol",
        }
    }
}

impl Restores for Call {
    async fn snapshots(&self) -> Answer<Snapshots> {
        let said = self
            .whole("snapshots\n", self.list_most.unwrap_or(MAX_SNAPSHOTS_REPLY))
            .await?;
        decode_snapshots(&said).map_err(|_| self.lost(Cause::NotProtocol))
    }

    async fn tree(&self, request: &TreeRequest) -> Answer<Tree> {
        let said = self
            .whole(&request.encode(), self.list_most.unwrap_or(MAX_TREE_REPLY))
            .await?;
        decode_tree(&said).map_err(|_| self.lost(Cause::NotProtocol))
    }

    /// The lines of progress that come before the reply are told as they arrive and not kept: each is
    /// bounded, and so is how many are read.
    async fn restore(&self, request: &RestoreRequest, told: Told) -> Answer<RestoreCounts> {
        let stream = self.connect(&request.encode()).await?;
        let mut reader = BufReader::new(stream);
        let deadline = Instant::now() + self.restore_wait;
        for _ in 0..MOST_LINES {
            let mut line = Vec::new();
            let read = timeout_at(
                deadline,
                (&mut reader).take(REPLY_LINE).read_until(b'\n', &mut line),
            )
            .await;
            read.map_err(|_| self.lost(Cause::TooSlow))?
                .map_err(|_| self.lost(Cause::Broken))?;
            if line.len() as u64 >= REPLY_LINE && line.last() != Some(&b'\n') {
                return Err(self.lost(Cause::TooLong));
            }
            let text = String::from_utf8(line).map_err(|_| self.lost(Cause::NotProtocol))?;
            let text = text
                .strip_suffix('\n')
                .ok_or_else(|| self.lost(Cause::Closed))?;
            match decode_progress(text) {
                Some(Ok(so_far)) => told(so_far),
                Some(Err(_)) => return Err(self.lost(Cause::NotProtocol)),
                None => return decode_reply(text).map_err(|_| self.lost(Cause::NotProtocol)),
            }
        }
        Err(self.lost(Cause::TooLong))
    }
}

/// The client of the class as the service uses it. The methods of the bus run on the executor of
/// zbus, which has no reactor and no clock of tokio: every call is made in a task of the runtime.
pub struct LocalRestores {
    runtime: Handle,
    call: Call,
}

impl LocalRestores {
    pub fn system() -> Self {
        Self::of(Call::system())
    }

    pub fn at(socket: impl Into<PathBuf>) -> Self {
        Self::of(Call::at(socket))
    }

    fn of(call: Call) -> Self {
        Self {
            runtime: Handle::current(),
            call,
        }
    }

    /// How long a call waits for the answer (the tests do not wait for half a minute).
    #[must_use]
    pub fn with_waits(self, list: Duration, restore: Duration) -> Self {
        Self::of(self.call.with_waits(list, restore))
    }

    /// The most bytes of a list that are taken (the tests make it small, to see the edge).
    #[must_use]
    pub fn with_list_most(self, most: usize) -> Self {
        Self::of(self.call.with_list_most(most))
    }

    /// What was the last thing that kept the class from answering.
    pub fn last_cause(&self) -> Option<Cause> {
        self.call.last_cause()
    }

    async fn on_the_runtime<T: Send + 'static>(
        &self,
        work: impl Future<Output = Answer<T>> + Send + 'static,
    ) -> Answer<T> {
        self.runtime.spawn(work).await.map_err(|_| Unreachable)?
    }
}

impl Restores for LocalRestores {
    async fn snapshots(&self) -> Answer<Snapshots> {
        let call = self.call.clone();
        self.on_the_runtime(async move { call.snapshots().await })
            .await
    }

    async fn tree(&self, request: &TreeRequest) -> Answer<Tree> {
        let (call, request) = (self.call.clone(), request.clone());
        self.on_the_runtime(async move { call.tree(&request).await })
            .await
    }

    async fn restore(&self, request: &RestoreRequest, told: Told) -> Answer<RestoreCounts> {
        let (call, request) = (self.call.clone(), request.clone());
        self.on_the_runtime(async move { call.restore(&request, told).await })
            .await
    }
}
