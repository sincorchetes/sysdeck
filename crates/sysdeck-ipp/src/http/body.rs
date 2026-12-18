use std::io::{BufRead, Read};

use super::{Head, line};
use crate::{
    error::{Error, HttpError},
    limits::{MAX_HEADER_BYTES, MAX_HEADER_LINES, MAX_MESSAGE_BYTES},
};

/// The longest chunk-size line: eight hex digits and nothing else.
const MAX_CHUNK_LINE: usize = 8;

pub(super) fn read<R: BufRead>(input: &mut R, head: &Head) -> Result<Vec<u8>, Error> {
    match (head.chunked, head.length) {
        (true, _) => chunked(input),
        (false, Some(length)) => sized(input, length),
        (false, None) => until_close(input),
    }
}

fn sized<R: BufRead>(input: &mut R, length: u64) -> Result<Vec<u8>, Error> {
    if length > MAX_MESSAGE_BYTES as u64 {
        return Err(HttpError::BodyTooLarge.into());
    }
    let mut body = Vec::new();
    input.by_ref().take(length).read_to_end(&mut body)?;
    if body.len() as u64 != length {
        return Err(HttpError::Truncated.into());
    }
    Ok(body)
}

fn until_close<R: BufRead>(input: &mut R) -> Result<Vec<u8>, Error> {
    let mut body = Vec::new();
    input
        .by_ref()
        .take(MAX_MESSAGE_BYTES as u64 + 1)
        .read_to_end(&mut body)?;
    if body.len() > MAX_MESSAGE_BYTES {
        return Err(HttpError::BodyTooLarge.into());
    }
    Ok(body)
}

fn chunked<R: BufRead>(input: &mut R) -> Result<Vec<u8>, Error> {
    let mut body = Vec::new();
    loop {
        let size = chunk_size(&line::read(input, MAX_CHUNK_LINE, HttpError::BadChunk)?)?;
        if size == 0 {
            return skip_trailers(input).map(|()| body);
        }
        if size > MAX_MESSAGE_BYTES - body.len() {
            return Err(HttpError::BodyTooLarge.into());
        }
        let before = body.len();
        input.by_ref().take(size as u64).read_to_end(&mut body)?;
        if body.len() - before != size {
            return Err(HttpError::Truncated.into());
        }
        let mut end = [0u8; 2];
        input.read_exact(&mut end)?;
        if &end != b"\r\n" {
            return Err(HttpError::BadChunk.into());
        }
    }
}

/// Hex digits only: a chunk extension (`;`), a sign, a prefix or a space is refused.
fn chunk_size(line: &[u8]) -> Result<usize, Error> {
    if line.is_empty() || !line.iter().all(u8::is_ascii_hexdigit) {
        return Err(HttpError::BadChunk.into());
    }
    let text = std::str::from_utf8(line).map_err(|_| HttpError::BadChunk)?;
    Ok(usize::from_str_radix(text, 16).map_err(|_| HttpError::BadChunk)?)
}

fn skip_trailers<R: BufRead>(input: &mut R) -> Result<(), Error> {
    let mut budget = MAX_HEADER_BYTES;
    for _ in 0..MAX_HEADER_LINES {
        let trailer = line::read(input, budget, HttpError::HeadersTooLarge)?;
        if trailer.is_empty() {
            return Ok(());
        }
        budget = budget.saturating_sub(trailer.len() + 2);
    }
    Err(HttpError::HeadersTooLarge.into())
}
