//! The passphrase of an encrypted dataset: the only secret ZFS is given. It is wiped when it is
//! dropped, never shown by `Debug`, and never put in a journal line or an argument list.

use std::{
    fs::File,
    io::{Read, Write},
    os::fd::OwnedFd,
};

use rustix::fs::{OFlags, fcntl_setfl};
use zeroize::Zeroizing;

/// What ZFS takes of a passphrase.
pub const MIN: usize = 8;
pub const MAX: usize = 512;

#[derive(Clone)]
pub struct Passphrase(Zeroizing<String>);

impl Passphrase {
    /// 8 to 512 bytes of text with no control character, which is also what keeps a tab or a
    /// newline out of the line it travels in.
    pub fn new(text: &str) -> Option<Self> {
        let fits = (MIN..=MAX).contains(&text.len());
        (fits && !text.chars().any(char::is_control)).then(|| Self(Zeroizing::new(text.to_owned())))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    /// A pipe that already holds the passphrase and has no writer: its read end is what travels
    /// over the bus, as a file descriptor, so that the passphrase is in no message, which the bus
    /// daemon could keep, copy or log. It fits in a pipe (`MAX` is far below what one holds).
    pub fn into_pipe(&self) -> std::io::Result<OwnedFd> {
        let (reader, mut writer) = std::io::pipe()?;
        writer.write_all(self.expose().as_bytes())?;
        drop(writer);
        Ok(reader.into())
    }

    /// The passphrase a pipe holds, if it holds one that is whole: it must already be written
    /// and closed (what is not there is not waited for, so a peer that keeps the pipe open and
    /// empty cannot hold the service), at most `MAX` bytes, and one `new` takes.
    pub fn from_pipe(fd: OwnedFd) -> Option<Self> {
        fcntl_setfl(&fd, OFlags::NONBLOCK).ok()?;
        let mut pipe = File::from(fd);
        // One more than the most, to know that there is more; and wiped, whatever happens.
        let mut buffer = Zeroizing::new([0_u8; MAX + 1]);
        let mut held = 0;
        loop {
            match pipe.read(&mut buffer[held..]) {
                Ok(0) => break,
                Ok(read) => held += read,
                Err(_) => return None,
            }
            if held > MAX {
                return None;
            }
        }
        Self::new(std::str::from_utf8(&buffer[..held]).ok()?)
    }
}

impl std::fmt::Debug for Passphrase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Passphrase(<hidden>)")
    }
}

impl PartialEq for Passphrase {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for Passphrase {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passphrase_is_text_of_the_length_zfs_takes() {
        assert!(Passphrase::new("12345678").is_some());
        assert!(Passphrase::new("correct horse battery staple ñ").is_some());
        assert!(Passphrase::new(&"x".repeat(MAX)).is_some());
        for bad in [
            "",
            "1234567",
            "tab\there1",
            "new\nline12",
            "bell\u{7}12345",
            &"x".repeat(MAX + 1),
        ] {
            assert!(Passphrase::new(bad).is_none(), "{bad:?}");
        }
    }

    /// A pipe holding `bytes`, and its writer, which is still open.
    fn pipe_with(bytes: &[u8]) -> (OwnedFd, std::io::PipeWriter) {
        let (reader, mut writer) = std::io::pipe().unwrap();
        writer.write_all(bytes).unwrap();
        (reader.into(), writer)
    }

    #[test]
    fn it_travels_in_a_pipe_and_comes_out_whole() {
        let secret = Passphrase::new("a passphrase for the pipe").unwrap();
        let fd = secret.into_pipe().unwrap();
        assert_eq!(Passphrase::from_pipe(fd), Some(secret));
        let longest = Passphrase::new(&"é".repeat(MAX / 2)).unwrap();
        assert_eq!(
            Passphrase::from_pipe(longest.into_pipe().unwrap()),
            Some(longest)
        );
    }

    #[test]
    fn a_pipe_that_is_not_whole_is_not_a_passphrase() {
        // Written and closed: the one that is whole.
        let (fd, writer) = pipe_with(b"closed and whole");
        drop(writer);
        assert!(Passphrase::from_pipe(fd).is_some());
        // Not closed, so it may still be getting more: not waited for, and refused.
        let (fd, _open) = pipe_with(b"still being written");
        assert!(Passphrase::from_pipe(fd).is_none());
        // Open and empty: nothing to wait for, and nothing to hold the caller.
        let (fd, _open) = pipe_with(b"");
        assert!(Passphrase::from_pipe(fd).is_none());
        for bytes in [
            &b""[..],
            b"short",
            b"bell\x07 in it",
            b"\xff\xfe not utf eight",
        ] {
            let (fd, writer) = pipe_with(bytes);
            drop(writer);
            assert!(Passphrase::from_pipe(fd).is_none(), "{bytes:?}");
        }
        let (fd, writer) = pipe_with(&[b'x'; MAX + 1]);
        drop(writer);
        assert!(Passphrase::from_pipe(fd).is_none(), "one byte too many");
        let (fd, writer) = pipe_with(&[b'x'; MAX]);
        drop(writer);
        assert!(Passphrase::from_pipe(fd).is_some(), "the most");
    }

    #[test]
    fn it_is_given_back_and_never_shown() {
        let secret = Passphrase::new("hunter2hunter2").unwrap();
        assert_eq!(secret.expose(), "hunter2hunter2");
        assert_eq!(format!("{secret:?}"), "Passphrase(<hidden>)");
        assert_eq!(secret, secret.clone());
        assert_ne!(secret, Passphrase::new("another-secret").unwrap());
    }
}
