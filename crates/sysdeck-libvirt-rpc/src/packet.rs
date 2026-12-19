//! One packet of the protocol: a length word that counts itself, a header of five words and the
//! payload. The length is checked before the body is read, so a peer cannot make us wait for or
//! hold more than `MAX_PACKET_BYTES`.

use std::io::{Read, Write};

use crate::{
    error::{Error, Result},
    limits::{HEADER_BYTES, LENGTH_BYTES, MAX_PACKET_BYTES},
    xdr::{Reader, Writer},
};

mod header;
pub use header::{Header, Kind, Status};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub header: Header,
    pub payload: Vec<u8>,
}

impl Packet {
    pub fn new(header: Header, payload: Vec<u8>) -> Self {
        Self { header, payload }
    }

    /// The bytes to send, the length word first.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let total = LENGTH_BYTES + HEADER_BYTES + self.payload.len();
        let declared = checked_length(total)?;
        let mut out = Writer::new();
        out.u32(declared);
        self.header.write(&mut out);
        let mut bytes = out.into_bytes();
        bytes.extend_from_slice(&self.payload);
        Ok(bytes)
    }

    /// One whole packet in memory, with nothing before or after it.
    pub fn decode(frame: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(frame);
        let declared = reader.u32()?;
        let total = check_length(declared)?;
        if frame.len() < total {
            return Err(Error::Truncated);
        }
        if frame.len() > total {
            return Err(Error::TrailingBytes(frame.len() - total));
        }
        Self::from_body(frame.get(LENGTH_BYTES..).ok_or(Error::Truncated)?)
    }

    /// The next packet of a stream. The declared length is checked first, and the body is read
    /// as it arrives, so a length that lies makes us read what is sent and no more.
    pub fn read(stream: &mut impl Read) -> Result<Self> {
        let mut word = [0u8; LENGTH_BYTES];
        let first = loop {
            match stream.read(&mut word) {
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                other => break other?,
            }
        };
        if first == 0 {
            return Err(Error::Closed);
        }
        stream.read_exact(word.get_mut(first..).ok_or(Error::Truncated)?)?;
        let total = check_length(u32::from_be_bytes(word))?;
        let wanted = total - LENGTH_BYTES;
        let mut body = Vec::new();
        stream.take(wanted as u64).read_to_end(&mut body)?;
        if body.len() < wanted {
            return Err(Error::Truncated);
        }
        Self::from_body(&body)
    }

    pub fn write(&self, stream: &mut impl Write) -> Result<()> {
        stream.write_all(&self.encode()?)?;
        Ok(())
    }

    fn from_body(body: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(body);
        let header = Header::read(&mut reader)?;
        let payload = body.get(HEADER_BYTES..).ok_or(Error::Truncated)?.to_vec();
        Ok(Self { header, payload })
    }
}

fn check_length(declared: u32) -> Result<usize> {
    let total = declared as usize;
    if total < LENGTH_BYTES + HEADER_BYTES {
        return Err(Error::PacketTooShort(declared));
    }
    if total > MAX_PACKET_BYTES {
        return Err(Error::PacketTooLarge(declared));
    }
    Ok(total)
}

fn checked_length(total: usize) -> Result<u32> {
    let declared = u32::try_from(total).map_err(|_| Error::PacketTooLarge(u32::MAX))?;
    check_length(declared)?;
    Ok(declared)
}

#[cfg(test)]
mod tests;
