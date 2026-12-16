//! The passphrase of an encrypted dataset: the only secret ZFS is given. It is wiped when it is
//! dropped, never shown by `Debug`, and never put in a journal line or an argument list.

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

    #[test]
    fn it_is_given_back_and_never_shown() {
        let secret = Passphrase::new("hunter2hunter2").unwrap();
        assert_eq!(secret.expose(), "hunter2hunter2");
        assert_eq!(format!("{secret:?}"), "Passphrase(<hidden>)");
        assert_eq!(secret, secret.clone());
        assert_ne!(secret, Passphrase::new("another-secret").unwrap());
    }
}
