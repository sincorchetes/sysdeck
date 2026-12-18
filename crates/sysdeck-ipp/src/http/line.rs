use std::io::{BufRead, Read};

use crate::error::{Error, HttpError};

/// Reads one line that ends in CRLF and returns it without the CRLF. At most `max` bytes may
/// come before the CRLF, otherwise the answer is `too_long`. A bare line feed, a lone carriage
/// return and a NUL are refused.
pub(super) fn read<R: BufRead>(
    input: &mut R,
    max: usize,
    too_long: HttpError,
) -> Result<Vec<u8>, Error> {
    let limit = max.saturating_add(2);
    let mut line = Vec::new();
    input
        .by_ref()
        .take(limit as u64)
        .read_until(b'\n', &mut line)?;
    if line.last() != Some(&b'\n') {
        return Err(if line.len() >= limit {
            too_long
        } else {
            HttpError::Truncated
        }
        .into());
    }
    line.truncate(line.len() - 1);
    if line.pop() != Some(b'\r') || line.iter().any(|&b| b == b'\r' || b == 0) {
        return Err(HttpError::BadHeader.into());
    }
    Ok(line)
}
