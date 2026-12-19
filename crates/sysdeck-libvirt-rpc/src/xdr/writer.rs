use crate::error::{Error, Result};

/// Builds the bytes of a call. What it writes is checked against the same bounds the reader uses.
#[derive(Default)]
pub struct Writer {
    out: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.out
    }

    pub fn u32(&mut self, value: u32) -> &mut Self {
        self.out.extend_from_slice(&value.to_be_bytes());
        self
    }

    pub fn i32(&mut self, value: i32) -> &mut Self {
        self.out.extend_from_slice(&value.to_be_bytes());
        self
    }

    pub fn u64(&mut self, value: u64) -> &mut Self {
        self.out.extend_from_slice(&value.to_be_bytes());
        self
    }

    pub fn i64(&mut self, value: i64) -> &mut Self {
        self.out.extend_from_slice(&value.to_be_bytes());
        self
    }

    pub fn bool(&mut self, value: bool) -> &mut Self {
        self.u32(u32::from(value))
    }

    pub fn fixed(&mut self, value: &[u8]) -> &mut Self {
        self.out.extend_from_slice(value);
        self.pad(value.len());
        self
    }

    pub fn opaque(&mut self, what: &'static str, value: &[u8], max: usize) -> Result<&mut Self> {
        if value.len() > max {
            return Err(Error::TooLong {
                what,
                len: value.len() as u64,
                max: max as u64,
            });
        }
        let len = u32::try_from(value.len()).map_err(|_| Error::TooLong {
            what,
            len: value.len() as u64,
            max: u64::from(u32::MAX),
        })?;
        self.u32(len).fixed(value);
        Ok(self)
    }

    pub fn string(&mut self, what: &'static str, value: &str, max: usize) -> Result<&mut Self> {
        if value.contains('\0') {
            return Err(Error::EmbeddedNul);
        }
        self.opaque(what, value.as_bytes(), max)
    }

    fn pad(&mut self, len: usize) {
        self.out.resize(self.out.len() + (4 - len % 4) % 4, 0);
    }
}
