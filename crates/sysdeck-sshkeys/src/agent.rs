//! The SSH agent of the session (`$SSH_AUTH_SOCK`): which keys it holds, and putting a key in
//! it or taking one out. The protocol is the one of `draft-miller-ssh-agent`, four messages
//! of it; the agent is a program of the user, reached by a socket the user owns, and what it
//! answers is read bounded and never trusted for a size.

use std::{path::Path, time::Duration};

use ssh_encoding::Encode;
use ssh_key::{HashAlg, PrivateKey, PublicKey};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::UnixStream,
    time::timeout,
};

const FAILURE: u8 = 5;
const SUCCESS: u8 = 6;
const REQUEST_IDENTITIES: u8 = 11;
const IDENTITIES_ANSWER: u8 = 12;
const ADD_IDENTITY: u8 = 17;
const REMOVE_IDENTITY: u8 = 18;

/// The largest answer taken, and the most keys read from one.
const MAX_ANSWER: usize = 256 * 1024;
const MAX_IDENTITIES: usize = 256;
/// How long the agent has to answer.
const WAIT: Duration = Duration::from_secs(3);

/// Why the agent did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// There is no agent: no socket named, or nobody on it.
    NoAgent,
    /// The program on the socket is of another user: nothing is said to it.
    Stranger,
    /// The agent said no.
    Refused,
    /// It did not answer in time, or what it said makes no sense.
    Broken,
}

impl From<std::io::Error> for Error {
    fn from(_: std::io::Error) -> Self {
        Self::Broken
    }
}

fn put_string(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&u32::try_from(bytes.len()).unwrap_or(u32::MAX).to_be_bytes());
    out.extend_from_slice(bytes);
}

/// One request and its answer, framed.
async fn ask<S>(stream: &mut S, message: &[u8]) -> Result<Vec<u8>, Error>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let length = u32::try_from(message.len()).map_err(|_| Error::Broken)?;
    stream.write_all(&length.to_be_bytes()).await?;
    stream.write_all(message).await?;
    stream.flush().await?;
    let mut head = [0_u8; 4];
    stream.read_exact(&mut head).await?;
    let size = usize::try_from(u32::from_be_bytes(head)).map_err(|_| Error::Broken)?;
    if size == 0 || size > MAX_ANSWER {
        return Err(Error::Broken);
    }
    let mut answer = vec![0_u8; size];
    stream.read_exact(&mut answer).await?;
    Ok(answer)
}

/// Reads a `string` off the front of `bytes`.
fn take_string<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (head, rest) = bytes.split_at_checked(4)?;
    let size = usize::try_from(u32::from_be_bytes(head.try_into().ok()?)).ok()?;
    let (text, rest) = rest.split_at_checked(size)?;
    *bytes = rest;
    Some(text)
}

/// Whether the answer is a plain yes.
fn success(answer: &[u8]) -> Result<(), Error> {
    match answer.first() {
        Some(&SUCCESS) => Ok(()),
        Some(&FAILURE) => Err(Error::Refused),
        _ => Err(Error::Broken),
    }
}

/// The fingerprints of the keys the agent on this stream holds.
pub async fn identities_over<S>(stream: &mut S) -> Result<Vec<String>, Error>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let answer = ask(stream, &[REQUEST_IDENTITIES]).await?;
    let mut rest = match answer.split_first() {
        Some((&IDENTITIES_ANSWER, rest)) => rest,
        Some((&FAILURE, _)) => return Err(Error::Refused),
        _ => return Err(Error::Broken),
    };
    let (count, tail) = rest.split_at_checked(4).ok_or(Error::Broken)?;
    rest = tail;
    let count = usize::try_from(u32::from_be_bytes(
        count.try_into().map_err(|_| Error::Broken)?,
    ))
    .map_err(|_| Error::Broken)?;
    let mut held = Vec::new();
    for _ in 0..count.min(MAX_IDENTITIES) {
        let blob = take_string(&mut rest).ok_or(Error::Broken)?;
        take_string(&mut rest).ok_or(Error::Broken)?;
        if let Ok(key) = PublicKey::from_bytes(blob) {
            held.push(key.fingerprint(HashAlg::Sha256).to_string());
        }
    }
    Ok(held)
}

/// Takes the key out of the agent on this stream.
pub async fn remove_over<S>(stream: &mut S, key: &PublicKey) -> Result<(), Error>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut message = vec![REMOVE_IDENTITY];
    put_string(&mut message, &key.to_bytes().map_err(|_| Error::Broken)?);
    success(&ask(stream, &message).await?)
}

/// Gives the agent on this stream a key, which must not be locked.
pub async fn add_over<S>(stream: &mut S, key: &PrivateKey) -> Result<(), Error>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    if key.is_encrypted() {
        return Err(Error::Broken);
    }
    let mut message = vec![ADD_IDENTITY];
    key.key_data()
        .encode(&mut message)
        .map_err(|_| Error::Broken)?;
    put_string(&mut message, key.comment().as_bytes());
    let answer = ask(stream, &message).await;
    // The secret part is in `message`: it does not stay in memory.
    zeroize::Zeroize::zeroize(&mut message);
    success(&answer?)
}

async fn connect(socket: Option<&Path>) -> Result<UnixStream, Error> {
    connect_as(socket, rustix::process::getuid().as_raw()).await
}

/// The agent at `socket`, if the program on the other end is of `user`. `$SSH_AUTH_SOCK` comes
/// from the environment, which another can have set to a socket of theirs: a key given to it
/// would be theirs (finding A-54 of the audit of 2026-12-29).
async fn connect_as(socket: Option<&Path>, user: u32) -> Result<UnixStream, Error> {
    let socket = socket.ok_or(Error::NoAgent)?;
    let stream = match timeout(WAIT, UnixStream::connect(socket)).await {
        Ok(Ok(stream)) => stream,
        _ => return Err(Error::NoAgent),
    };
    let peer = stream.peer_cred().map_err(|_| Error::NoAgent)?;
    if peer.uid() != user {
        return Err(Error::Stranger);
    }
    Ok(stream)
}

/// The fingerprints held by the agent at `socket`.
pub async fn identities(socket: Option<&Path>) -> Result<Vec<String>, Error> {
    let mut stream = connect(socket).await?;
    timeout(WAIT, identities_over(&mut stream))
        .await
        .map_err(|_| Error::Broken)?
}

pub async fn remove(socket: Option<&Path>, key: &PublicKey) -> Result<(), Error> {
    let mut stream = connect(socket).await?;
    timeout(WAIT, remove_over(&mut stream, key))
        .await
        .map_err(|_| Error::Broken)?
}

pub async fn add(socket: Option<&Path>, key: &PrivateKey) -> Result<(), Error> {
    let mut stream = connect(socket).await?;
    timeout(WAIT, add_over(&mut stream, key))
        .await
        .map_err(|_| Error::Broken)?
}

#[cfg(test)]
mod tests;
