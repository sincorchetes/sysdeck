use crate::error::{Error, Result};

/// Reads values from a slice. Nothing is copied or allocated for a value the data cannot hold.
pub struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    pub fn remaining(&self) -> usize {
        self.bytes.len()
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        if count > self.bytes.len() {
            return Err(Error::Truncated);
        }
        let (taken, rest) = self.bytes.split_at(count);
        self.bytes = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| Error::Truncated)
    }

    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    pub fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.array()?))
    }

    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_be_bytes(self.array()?))
    }

    pub fn i64(&mut self) -> Result<i64> {
        Ok(i64::from_be_bytes(self.array()?))
    }

    pub fn f64(&mut self) -> Result<f64> {
        Ok(f64::from_bits(self.u64()?))
    }

    /// Only 0 and 1 are booleans.
    pub fn bool(&mut self) -> Result<bool> {
        match self.u32()? {
            0 => Ok(false),
            1 => Ok(true),
            word => Err(Error::BadBool(word)),
        }
    }

    /// A value of fixed size, as the UUID of a domain.
    pub fn fixed<const N: usize>(&mut self) -> Result<[u8; N]> {
        let value = self.array()?;
        self.padding(N)?;
        Ok(value)
    }

    /// Bytes with their length in front, at most `max`.
    pub fn opaque(&mut self, what: &'static str, max: usize) -> Result<&'a [u8]> {
        let len = self.length(what, max)?;
        let value = self.take(len)?;
        self.padding(len)?;
        Ok(value)
    }

    /// UTF-8 with its length in front, at most `max` bytes and with no NUL.
    pub fn string(&mut self, what: &'static str, max: usize) -> Result<&'a str> {
        let value = std::str::from_utf8(self.opaque(what, max)?).map_err(|_| Error::BadUtf8)?;
        if value.contains('\0') {
            return Err(Error::EmbeddedNul);
        }
        Ok(value)
    }

    /// The count of an array: at most `max`, and no more than the data left could hold at
    /// `least_bytes` for each element, so a lying count allocates nothing.
    pub fn count(&mut self, what: &'static str, max: usize, least_bytes: usize) -> Result<usize> {
        let len = self.length(what, max)?;
        let needed = (len as u64).saturating_mul(least_bytes as u64);
        if needed > self.bytes.len() as u64 {
            return Err(Error::Truncated);
        }
        Ok(len)
    }

    /// A value that may be missing: a boolean, then the value when it is true.
    pub fn optional<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<Option<T>> {
        if self.bool()? {
            read(self).map(Some)
        } else {
            Ok(None)
        }
    }

    /// The end of the value: nothing may be left.
    pub fn finish(self) -> Result<()> {
        match self.bytes.len() {
            0 => Ok(()),
            left => Err(Error::TrailingBytes(left)),
        }
    }

    fn length(&mut self, what: &'static str, max: usize) -> Result<usize> {
        let len = self.u32()?;
        if u64::from(len) > max as u64 {
            return Err(Error::TooLong {
                what,
                len: u64::from(len),
                max: max as u64,
            });
        }
        Ok(len as usize)
    }

    fn padding(&mut self, len: usize) -> Result<()> {
        let pad = self.take((4 - len % 4) % 4)?;
        if pad.iter().any(|byte| *byte != 0) {
            return Err(Error::BadPadding);
        }
        Ok(())
    }
}
