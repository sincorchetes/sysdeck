//! The payload of a reply whose status is an error (`remote_error`): every field is read and
//! bounded, and only the code, the domain of the error and its text are kept.

use crate::{error::Result, protocol::MAX_ERROR_TEXT_BYTES, xdr::Reader};

const MAX_NAME_BYTES: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteError {
    /// `virErrorNumber`.
    pub code: i32,
    /// `virErrorDomain`: which part of libvirt complained.
    pub domain: i32,
    /// The text of the daemon with control characters replaced, as it is shown to the user.
    pub message: String,
}

impl RemoteError {
    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(payload);
        let code = reader.i32()?;
        let domain = reader.i32()?;
        let message = reader.optional(|r| r.string("error text", MAX_ERROR_TEXT_BYTES))?;
        let _level = reader.i32()?;
        reader.optional(|r| {
            r.string("domain name", MAX_NAME_BYTES)?;
            r.fixed::<16>()?;
            r.i32()
        })?;
        for _ in 0..3 {
            reader.optional(|r| r.string("error detail", MAX_ERROR_TEXT_BYTES))?;
        }
        reader.i32()?;
        reader.i32()?;
        reader.optional(|r| {
            r.string("network name", MAX_NAME_BYTES)?;
            r.fixed::<16>()
        })?;
        reader.finish()?;
        Ok(Self {
            code,
            domain,
            message: tidy(message.unwrap_or_default()),
        })
    }
}

fn tidy(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}
