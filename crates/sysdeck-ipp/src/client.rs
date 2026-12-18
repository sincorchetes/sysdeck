//! The blocking client over the unix socket of cupsd.
//!
//! **Who is who.** cupsd decides what the caller may do from the credentials of the peer of the
//! socket (the kernel's, not ours): the client sends no password and holds no group. The other
//! direction is the socket's path: `/run/cups` belongs to root, so only root can put a socket
//! there, and [`Client::local`] also checks that the socket is owned by root before it connects.
//! The check and the `connect` are two steps on a path, which is safe only because no user can
//! write to that folder; a client for another path does not check unless told to.
//!
//! **Deadline.** One deadline covers the exchange, so a server that sends a byte at a time ends
//! it. `connect` on a unix socket has no timeout in `std`: a listener that never accepts and has
//! a full queue can block it (cupsd does not do this).

use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::{fs::FileTypeExt, fs::MetadataExt, net::UnixStream},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use crate::{
    codes::Status,
    error::{Error, WireError},
    http,
    limits::{DEFAULT_TIMEOUT, MAX_NAME_BYTES, TEXT_WIDTH},
    sanitize::{SafeText, sanitize},
    wire::{self, Attribute, Group, GroupKind, Message, StringKind},
};

pub const CUPS_SOCKET: &str = "/run/cups/cups.sock";
const ROOT: u32 = 0;

pub struct Client {
    socket: PathBuf,
    timeout: Duration,
    owner: Option<u32>,
    user: String,
    last_id: AtomicU32,
}

impl Client {
    /// The socket of the system's cupsd, which must belong to root.
    pub fn local() -> Self {
        let user = env::var("USER")
            .or_else(|_| env::var("LOGNAME"))
            .unwrap_or_else(|_| "anonymous".into());
        Self::at(CUPS_SOCKET).requiring_owner(ROOT).acting_as(&user)
    }

    /// A socket at any path (tests): no owner is checked unless [`Client::requiring_owner`].
    pub fn at(socket: impl Into<PathBuf>) -> Self {
        Self {
            socket: socket.into(),
            timeout: DEFAULT_TIMEOUT,
            owner: None,
            user: "anonymous".into(),
            last_id: AtomicU32::new(0),
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Refuses to connect unless the socket file is owned by `uid`.
    pub fn requiring_owner(mut self, uid: u32) -> Self {
        self.owner = Some(uid);
        self
    }

    /// The name sent as `requesting-user-name`, which cupsd uses for `my-jobs`.
    pub fn acting_as(mut self, user: &str) -> Self {
        self.user = outgoing_name(user);
        self
    }

    pub(crate) fn user(&self) -> &str {
        &self.user
    }

    /// Sends one operation and returns the answer when its status is a success. `attributes`
    /// follow the two that every request starts with.
    pub fn call(
        &self,
        resource: &str,
        operation: u16,
        attributes: Vec<Attribute>,
        data: Vec<u8>,
    ) -> Result<Message, Error> {
        self.call_with_groups(resource, operation, attributes, Vec::new(), data)
    }

    /// The same, with groups of attributes after the operation's: what a subscription asks for.
    pub fn call_with_groups(
        &self,
        resource: &str,
        operation: u16,
        attributes: Vec<Attribute>,
        more: Vec<Group>,
        data: Vec<u8>,
    ) -> Result<Message, Error> {
        let mut operation_attributes = vec![
            Attribute::string("attributes-charset", StringKind::Charset, "utf-8"),
            Attribute::string(
                "attributes-natural-language",
                StringKind::NaturalLanguage,
                "en",
            ),
        ];
        operation_attributes.extend(attributes);
        let request_id = self.last_id.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let request = Message {
            version: (1, 1),
            code: operation,
            request_id,
            groups: [
                vec![Group::new(GroupKind::Operation, operation_attributes)],
                more,
            ]
            .concat(),
            data,
        };
        let answer = wire::decode(&self.exchange(resource, &wire::encode(&request)?)?)?;
        if answer.request_id != request_id {
            return Err(WireError::Misplaced("request id").into());
        }
        succeeded(answer)
    }

    fn exchange(&self, resource: &str, body: &[u8]) -> Result<Vec<u8>, Error> {
        let deadline = Instant::now() + self.timeout;
        let stream = self.connect()?;
        let mut timed = Timed {
            stream: &stream,
            deadline,
        };
        http::write_request(&mut timed, resource, body)?;
        http::read_response(timed)
    }

    fn connect(&self) -> Result<UnixStream, Error> {
        if let Some(uid) = self.owner {
            check_owner(&self.socket, uid)?;
        }
        Ok(UnixStream::connect(&self.socket)?)
    }
}

fn check_owner(path: &Path, uid: u32) -> Result<(), Error> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_socket() && meta.uid() == uid {
        Ok(())
    } else {
        Err(Error::UntrustedPeer)
    }
}

fn succeeded(answer: Message) -> Result<Message, Error> {
    let status = Status(answer.code);
    if status.is_success() {
        return Ok(answer);
    }
    let message = answer
        .groups_of(GroupKind::Operation)
        .filter_map(|group| group.attribute("status-message"))
        .filter_map(|attribute| attribute.first()?.as_str())
        .next()
        .map_or_else(SafeText::default, |text| SafeText::new(text, TEXT_WIDTH));
    Err(Error::Ipp { status, message })
}

/// A text for a `name` value: no controls, at most 255 bytes.
pub(crate) fn outgoing_name(raw: &str) -> String {
    let mut name = sanitize(raw, MAX_NAME_BYTES);
    while name.len() > MAX_NAME_BYTES {
        name.pop();
    }
    name
}

/// The stream with the time that is left of the deadline on every read and write.
struct Timed<'a> {
    stream: &'a UnixStream,
    deadline: Instant,
}

impl Timed<'_> {
    fn left(&self) -> io::Result<Duration> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            Err(io::ErrorKind::TimedOut.into())
        } else {
            Ok(left)
        }
    }
}

impl Read for Timed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream.set_read_timeout(Some(self.left()?))?;
        let mut stream = self.stream;
        stream.read(buf)
    }
}

impl Write for Timed<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.set_write_timeout(Some(self.left()?))?;
        let mut stream = self.stream;
        stream.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
