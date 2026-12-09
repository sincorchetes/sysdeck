//! The protocol of greetd: a length (four bytes, in the machine's byte order) and a JSON message,
//! over the Unix socket that `$GREETD_SOCK` names.
//!
//! greetd is trusted but what it says is still read as untrusted: a message is never longer than
//! [`MAX_MESSAGE`], and one that is not understood is an error, never a panic.

use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
};

use serde::{Deserialize, Serialize};

/// The longest message taken or sent, in bytes.
pub const MAX_MESSAGE: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    CreateSession {
        username: String,
    },
    /// The answer to a question of PAM; `None` for a message that is not one.
    PostAuthMessageResponse {
        response: Option<String>,
    },
    StartSession {
        cmd: Vec<String>,
        env: Vec<String>,
    },
    CancelSession,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// The login failed: a wrong password or an unknown user.
    AuthError,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    /// A question whose answer is shown as it is typed.
    Visible,
    /// A question whose answer is hidden: a password.
    Secret,
    Info,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    Success,
    Error {
        error_type: ErrorKind,
        description: String,
    },
    AuthMessage {
        auth_message_type: MessageKind,
        auth_message: String,
    },
}

/// Whatever greetd is reached through, so the login can be tried without it.
pub trait Greetd {
    fn call(&mut self, request: &Request) -> io::Result<Response>;
}

/// greetd over a stream.
pub struct Socket<S: Read + Write>(pub S);

impl Socket<UnixStream> {
    /// The socket greetd gave this program, which only a greeter started by greetd has.
    pub fn connect() -> io::Result<Self> {
        let path = std::env::var_os("GREETD_SOCK")
            .ok_or_else(|| io::Error::other("GREETD_SOCK is not set: this is not run by greetd"))?;
        UnixStream::connect(path).map(Self)
    }
}

impl<S: Read + Write> Greetd for Socket<S> {
    fn call(&mut self, request: &Request) -> io::Result<Response> {
        send(&mut self.0, request)?;
        receive(&mut self.0)
    }
}

fn send(stream: &mut impl Write, request: &Request) -> io::Result<()> {
    let body = serde_json::to_vec(request).map_err(io::Error::other)?;
    if body.len() > MAX_MESSAGE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "message too long",
        ));
    }
    let length = u32::try_from(body.len()).map_err(io::Error::other)?;
    stream.write_all(&length.to_ne_bytes())?;
    stream.write_all(&body)?;
    stream.flush()
}

fn receive(stream: &mut impl Read) -> io::Result<Response> {
    let mut length = [0; 4];
    stream.read_exact(&mut length)?;
    let length = usize::try_from(u32::from_ne_bytes(length)).unwrap_or(usize::MAX);
    if length > MAX_MESSAGE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "greetd sent a message that is too long",
        ));
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body)?;
    serde_json::from_slice(&body)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("greetd said {e}")))
}

#[cfg(test)]
mod tests;
