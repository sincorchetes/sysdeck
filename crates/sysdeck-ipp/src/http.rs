//! The little HTTP/1.1 that cupsd needs: one `POST` of `application/ipp` per connection, and an
//! answer read with every size bounded. No redirect is followed, no compression is accepted and
//! anything out of the ordinary (two lengths, a chunk extension, a bare line feed) is an error.

use std::io::{BufRead, BufReader, Read, Write};

use crate::{
    error::{Error, HttpError},
    limits::{MAX_HEADER_BYTES, MAX_HEADER_LINES},
};

mod body;
mod head;
mod line;

use head::Head;

/// Sends the request: `resource` is a path built by this crate, never text of a user.
pub(crate) fn write_request<W: Write>(
    out: &mut W,
    resource: &str,
    body: &[u8],
) -> Result<(), Error> {
    if !resource.starts_with('/') || !resource.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(HttpError::BadResource.into());
    }
    let head = format!(
        "POST {resource} HTTP/1.1\r\nHost: localhost\r\nUser-Agent: sysdeck-ipp\r\n\
         Content-Type: application/ipp\r\nAccept: application/ipp\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    out.write_all(head.as_bytes())?;
    out.write_all(body)?;
    out.flush()?;
    Ok(())
}

/// Reads the answer and returns its body, which must be IPP.
pub(crate) fn read_response<R: Read>(input: R) -> Result<Vec<u8>, Error> {
    let mut input = BufReader::with_capacity(4096, input);
    let mut budget = MAX_HEADER_BYTES;
    let status = take_line(&mut input, &mut budget)?;
    head::check_status(&status)?;
    let mut lines = 1;
    let mut head = Head::default();
    loop {
        let line = take_line(&mut input, &mut budget)?;
        if line.is_empty() {
            break;
        }
        lines += 1;
        if lines > MAX_HEADER_LINES {
            return Err(HttpError::HeadersTooLarge.into());
        }
        head.add(&line)?;
    }
    head.check()?;
    body::read(&mut input, &head)
}

/// One line of the head, charged to the budget of the whole head.
fn take_line<R: BufRead>(input: &mut R, budget: &mut usize) -> Result<Vec<u8>, Error> {
    let line = line::read(input, *budget, HttpError::HeadersTooLarge)?;
    *budget = budget.saturating_sub(line.len() + 2);
    Ok(line)
}

#[cfg(test)]
mod tests;
