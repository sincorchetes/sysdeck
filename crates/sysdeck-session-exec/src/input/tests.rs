use std::io::Cursor;

use super::*;

/// A reader that gives one byte at a time and says how many it gave, as a pipe may.
struct Counting<'a> {
    bytes: &'a [u8],
    gave: usize,
}

impl Read for Counting<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.gave == self.bytes.len() || buffer.is_empty() {
            return Ok(0);
        }
        buffer[0] = self.bytes[self.gave];
        self.gave += 1;
        Ok(1)
    }
}

#[test]
fn the_environment_is_read_to_the_end() {
    assert_eq!(
        read_to_end(Cursor::new(b"A=1\0B=2\0")).unwrap(),
        b"A=1\0B=2\0"
    );
    assert!(read_to_end(Cursor::new(b"")).unwrap().is_empty());
}

#[test]
fn an_environment_that_is_too_long_is_refused_and_the_most_is_taken() {
    let most = vec![b'a'; MAX_ENV_BYTES];
    assert_eq!(read_to_end(&most[..]).unwrap().len(), MAX_ENV_BYTES);
    let over = vec![b'a'; MAX_ENV_BYTES + 1];
    assert!(matches!(read_to_end(&over[..]), Err(Error::Environment(_))));
}

#[test]
fn up_to_the_terminator_and_not_a_byte_more() {
    let mut reader = Counting {
        bytes: b"A=1\0B=2\0\0the secret",
        gave: 0,
    };
    assert_eq!(read_until_terminator(&mut reader).unwrap(), b"A=1\0B=2\0");
    // What follows is untouched: this is what is left for the program that is started.
    assert_eq!(reader.gave, b"A=1\0B=2\0\0".len());
}

#[test]
fn an_empty_environment_is_just_the_terminator() {
    let mut reader = Counting {
        bytes: b"\0secret",
        gave: 0,
    };
    assert!(read_until_terminator(&mut reader).unwrap().is_empty());
    assert_eq!(reader.gave, 1);
}

#[test]
fn what_ends_without_a_terminator_is_refused_and_nothing_is_guessed() {
    for input in [&b""[..], b"A=1", b"A=1\0", b"A=1\0B=2"] {
        assert!(
            matches!(read_until_terminator(input), Err(Error::Environment(_))),
            "{input:?}"
        );
    }
}

#[test]
fn a_secret_cannot_be_taken_for_the_environment() {
    // Nothing separates them but the terminator: without it the secret would be read as entries.
    let input = b"A=1\0hunter2";
    assert!(read_until_terminator(&input[..]).is_err());
}

#[test]
fn an_environment_that_never_ends_is_refused_at_the_most() {
    let mut entries = Vec::new();
    while entries.len() <= MAX_ENV_BYTES {
        entries.extend_from_slice(b"A=1\0");
    }
    let mut hostile = entries;
    hostile.extend_from_slice(b"B=2");
    // Every entry is fine and the terminator never comes: it is the length that stops it.
    assert!(matches!(
        read_until_terminator(&hostile[..]),
        Err(Error::Environment("it is longer than it may be"))
    ));
}

#[test]
fn an_interrupted_read_is_tried_again() {
    struct Once(bool, &'static [u8]);
    impl Read for Once {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if !self.0 {
                self.0 = true;
                return Err(io::ErrorKind::Interrupted.into());
            }
            let n = self.1.len().min(buffer.len()).min(1);
            buffer[..n].copy_from_slice(&self.1[..n]);
            self.1 = &self.1[n..];
            Ok(n)
        }
    }
    assert_eq!(
        read_until_terminator(Once(false, b"A=1\0\0")).unwrap(),
        b"A=1\0"
    );
}

#[test]
fn another_error_is_said() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("no"))
        }
    }
    assert!(matches!(
        read_until_terminator(Broken),
        Err(Error::Step(..))
    ));
    assert!(matches!(read_to_end(Broken), Err(Error::Step(..))));
}

#[test]
fn the_longest_environment_is_read_and_one_byte_more_is_refused() {
    let mut longest = vec![b'a'; MAX_ENV_BYTES - 1];
    longest.extend([0, 0]);
    assert_eq!(
        read_until_terminator(&longest[..]).unwrap().len(),
        MAX_ENV_BYTES
    );
    let mut too_long = vec![b'a'; MAX_ENV_BYTES];
    too_long.extend([0, 0]);
    assert!(read_until_terminator(&too_long[..]).is_err());
}

#[test]
fn the_unbuffered_input_gives_what_is_in_the_descriptor_and_no_more_than_asked() {
    let (reader, writer) = nix::unistd::pipe().unwrap();
    nix::unistd::write(&writer, b"ab\0\0secret").unwrap();
    let mut input = Unbuffered(reader);
    let read = read_until_terminator(&mut input).unwrap();
    assert_eq!(read, b"ab\0");
    let mut rest = [0_u8; 16];
    let taken = input.read(&mut rest).unwrap();
    assert_eq!(&rest[..taken], b"secret");
}
