use crate::error::{Error, HttpError};

/// What the headers of the answer say about its body.
#[derive(Default)]
pub(super) struct Head {
    pub length: Option<u64>,
    pub chunked: bool,
    content_type_seen: bool,
    ipp: bool,
}

/// Only `200` is an answer: a redirect or an authentication request is an error, not followed.
pub(super) fn check_status(line: &[u8]) -> Result<(), Error> {
    let text = std::str::from_utf8(line).map_err(|_| HttpError::BadStatusLine)?;
    let rest = text
        .strip_prefix("HTTP/1.1 ")
        .or_else(|| text.strip_prefix("HTTP/1.0 "))
        .ok_or(HttpError::BadStatusLine)?;
    let (code, reason) = rest.split_at_checked(3).ok_or(HttpError::BadStatusLine)?;
    if !code.bytes().all(|b| b.is_ascii_digit()) || !(reason.is_empty() || reason.starts_with(' '))
    {
        return Err(HttpError::BadStatusLine.into());
    }
    let code: u16 = code.parse().map_err(|_| HttpError::BadStatusLine)?;
    if code == 200 {
        Ok(())
    } else {
        Err(HttpError::Status(code).into())
    }
}

impl Head {
    pub(super) fn add(&mut self, line: &[u8]) -> Result<(), Error> {
        let text = std::str::from_utf8(line).map_err(|_| HttpError::BadHeader)?;
        let (name, value) = text.split_once(':').ok_or(HttpError::BadHeader)?;
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(HttpError::BadHeader.into());
        }
        let value = value.trim_matches([' ', '\t']);
        match name.to_ascii_lowercase().as_str() {
            "content-length" => self.set_length(value),
            "transfer-encoding" => self.set_chunked(value),
            "content-type" => self.set_type(value),
            "content-encoding" if !value.eq_ignore_ascii_case("identity") => {
                Err(HttpError::UnsupportedEncoding.into())
            }
            _ => Ok(()),
        }
    }

    pub(super) fn check(&self) -> Result<(), Error> {
        if self.chunked && self.length.is_some() {
            return Err(HttpError::BadHeader.into());
        }
        if !self.ipp {
            return Err(HttpError::NotIpp.into());
        }
        Ok(())
    }

    fn set_length(&mut self, value: &str) -> Result<(), Error> {
        let digits =
            !value.is_empty() && value.len() <= 18 && value.bytes().all(|b| b.is_ascii_digit());
        let length: u64 = value
            .parse()
            .ok()
            .filter(|_| digits)
            .ok_or(HttpError::BadContentLength)?;
        if self.length.is_some_and(|before| before != length) {
            return Err(HttpError::BadContentLength.into());
        }
        self.length = Some(length);
        Ok(())
    }

    fn set_chunked(&mut self, value: &str) -> Result<(), Error> {
        if self.chunked || !value.eq_ignore_ascii_case("chunked") {
            return Err(HttpError::UnsupportedEncoding.into());
        }
        self.chunked = true;
        Ok(())
    }

    fn set_type(&mut self, value: &str) -> Result<(), Error> {
        if self.content_type_seen {
            return Err(HttpError::BadHeader.into());
        }
        self.content_type_seen = true;
        let value = value.to_ascii_lowercase();
        self.ipp = value
            .strip_prefix("application/ipp")
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([';', ' ', '\t']));
        Ok(())
    }
}
