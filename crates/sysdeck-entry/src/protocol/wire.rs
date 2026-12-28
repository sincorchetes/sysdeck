//! The pieces a message is made of, read from a stream and written to a buffer.

use std::io::{Read, Take, Write};

use sysdeck_pam::{MAX_SECRET, Secret};

use super::{MAX_FRAME, ProtocolError};

/// The length of the next message, read from its header and checked before anything else is.
pub(super) fn frame_len(reader: &mut impl Read) -> Result<usize, ProtocolError> {
    let mut header = [0; 4];
    reader.read_exact(&mut header)?;
    let len = usize::try_from(u32::from_be_bytes(header)).unwrap_or(usize::MAX);
    match len {
        0 => Err(ProtocolError::Malformed("an empty message")),
        1..=MAX_FRAME => Ok(len),
        _ => Err(ProtocolError::Oversized),
    }
}

pub(super) fn byte(body: &mut impl Read) -> Result<u8, ProtocolError> {
    let mut one = [0; 1];
    body.read_exact(&mut one)?;
    Ok(one[0])
}

pub(super) fn short(body: &mut impl Read) -> Result<u16, ProtocolError> {
    let mut two = [0; 2];
    body.read_exact(&mut two)?;
    Ok(u16::from_be_bytes(two))
}

pub(super) fn flag(body: &mut impl Read) -> Result<bool, ProtocolError> {
    match byte(body)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(ProtocolError::Malformed("a flag that is neither 0 nor 1")),
    }
}

/// A text of at most `max` bytes, UTF-8, with no control characters (an escape sequence is not
/// text).
pub(super) fn text(body: &mut impl Read, max: usize) -> Result<String, ProtocolError> {
    let len = usize::from(short(body)?);
    if len > max {
        return Err(ProtocolError::Malformed("a text that is too long"));
    }
    let mut bytes = vec![0; len];
    body.read_exact(&mut bytes)?;
    let text = String::from_utf8(bytes)
        .map_err(|_| ProtocolError::Malformed("a text that is not UTF-8"))?;
    clean(&text)?;
    Ok(text)
}

pub(super) fn secret(body: &mut impl Read) -> Result<Secret, ProtocolError> {
    let len = usize::from(short(body)?);
    if len > MAX_SECRET {
        return Err(ProtocolError::Malformed("an answer that is too long"));
    }
    Ok(Secret::read_from(body, len)?)
}

/// Whether the message was read to its end and no byte is left over.
pub(super) fn finished<R: Read>(body: &Take<R>) -> Result<(), ProtocolError> {
    if body.limit() == 0 {
        Ok(())
    } else {
        Err(ProtocolError::Malformed("bytes left after the message"))
    }
}

fn clean(text: &str) -> Result<(), ProtocolError> {
    if text.chars().any(char::is_control) {
        Err(ProtocolError::Malformed("a text with control characters"))
    } else {
        Ok(())
    }
}

pub(super) fn put_short(out: &mut Vec<u8>, value: usize) -> Result<(), ProtocolError> {
    let value =
        u16::try_from(value).map_err(|_| ProtocolError::Malformed("a number that is too big"))?;
    out.extend_from_slice(&value.to_be_bytes());
    Ok(())
}

pub(super) fn put_flag(out: &mut Vec<u8>, value: bool) {
    out.push(u8::from(value));
}

/// Checks a text as it is checked when read, so a message is never sent that the other side
/// would refuse.
pub(super) fn put_text(out: &mut Vec<u8>, text: &str, max: usize) -> Result<(), ProtocolError> {
    if text.len() > max {
        return Err(ProtocolError::Malformed("a text that is too long"));
    }
    clean(text)?;
    put_short(out, text.len())?;
    out.extend_from_slice(text.as_bytes());
    Ok(())
}

/// The header and the payload, in one write.
pub(super) fn send(writer: &mut impl Write, payload: &[u8]) -> Result<(), ProtocolError> {
    let len = frame_header(payload.len())?;
    let mut message = Vec::with_capacity(payload.len().saturating_add(4));
    message.extend_from_slice(&len);
    message.extend_from_slice(payload);
    writer.write_all(&message)?;
    writer.flush()?;
    Ok(())
}

pub(super) fn frame_header(len: usize) -> Result<[u8; 4], ProtocolError> {
    if len == 0 || len > MAX_FRAME {
        return Err(ProtocolError::Oversized);
    }
    let len = u32::try_from(len).map_err(|_| ProtocolError::Oversized)?;
    Ok(len.to_be_bytes())
}
