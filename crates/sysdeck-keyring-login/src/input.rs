//! The password, from the input of the program: exactly the bytes that came, bounded, as text,
//! in memory that is wiped when it is dropped.

use std::io::Read;

use zeroize::Zeroizing;

/// The most bytes a password may have here: the protocol of the login manager refuses an answer
/// of more than 512, so more than this is not a password that came from it.
pub const MOST: usize = 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    Empty,
    TooLong,
    NotText,
    Io,
}

/// What `reader` holds, to its end. A newline is a character of the password like any other: the
/// login manager writes none.
pub fn read_password(reader: impl Read) -> Result<Zeroizing<String>, Refused> {
    // Room for the longest password and the byte more that says it is too long, made once: a
    // buffer that grows is moved, and what it leaves behind is not wiped.
    let mut bytes = Zeroizing::new(Vec::with_capacity(MOST + 2));
    reader
        .take(MOST as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Refused::Io)?;
    if bytes.is_empty() {
        return Err(Refused::Empty);
    }
    if bytes.len() > MOST {
        return Err(Refused::TooLong);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| Refused::NotText)?;
    Ok(Zeroizing::new(text.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bytes_that_came_are_the_password() {
        assert_eq!(
            read_password(&b"correct horse"[..]).unwrap().as_str(),
            "correct horse"
        );
        assert_eq!(read_password(&b"a\n"[..]).unwrap().as_str(), "a\n");
        assert_eq!(
            read_password("contraseña ñ".as_bytes()).unwrap().as_str(),
            "contraseña ñ"
        );
    }

    #[test]
    fn the_room_of_what_is_read_is_made_once_whatever_its_length() {
        // What is read is not seen from outside; the copy that is given back is exact, so a
        // password of the most is given whole and one of a byte is too.
        for len in [1, MOST / 2, MOST] {
            let given = read_password(&vec![b'a'; len][..]).unwrap();
            assert_eq!((given.len(), given.capacity()), (len, len));
        }
    }

    #[test]
    fn nothing_is_not_a_password() {
        assert_eq!(read_password(&b""[..]), Err(Refused::Empty));
    }

    #[test]
    fn the_most_is_taken_and_one_more_is_not() {
        let most = vec![b'a'; MOST];
        assert_eq!(read_password(&most[..]).unwrap().len(), MOST);
        let over = vec![b'a'; MOST + 1];
        assert_eq!(read_password(&over[..]), Err(Refused::TooLong));
        let huge = std::io::repeat(b'a').take(10_000_000);
        assert_eq!(read_password(huge), Err(Refused::TooLong));
    }

    #[test]
    fn what_is_not_text_is_refused() {
        assert_eq!(read_password(&[0xff, 0xfe][..]), Err(Refused::NotText));
    }

    #[test]
    fn a_reader_that_fails_is_an_error() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("no"))
            }
        }
        assert_eq!(read_password(Broken), Err(Refused::Io));
    }
}
