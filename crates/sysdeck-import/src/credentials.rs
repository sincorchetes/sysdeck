//! What opens a protected file: a password, a key file, or both (KeePass takes either or both).
//! Both are held in memory that is wiped, and neither is ever printed.

use zeroize::Zeroizing;

#[derive(Default, Clone, PartialEq, Eq)]
pub struct Credentials {
    pub password: Option<Zeroizing<String>>,
    /// The bytes of the key file, at most [`MAX_KEY_FILE`].
    pub key_file: Option<Zeroizing<Vec<u8>>>,
}

/// Most bytes of a key file that are taken.
pub const MAX_KEY_FILE: usize = 1024 * 1024;

impl std::fmt::Debug for Credentials {
    /// What is given, never what it is.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("password", &self.password.as_ref().map(|_| "<hidden>"))
            .field("key_file", &self.key_file.as_ref().map(|_| "<hidden>"))
            .finish()
    }
}

impl Credentials {
    pub fn with_password(password: &str) -> Self {
        Self {
            password: Some(Zeroizing::new(password.to_owned())),
            key_file: None,
        }
    }

    /// Whether neither a password nor a key file was given.
    pub fn is_empty(&self) -> bool {
        self.password.as_ref().is_none_or(|p| p.is_empty()) && self.key_file.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_shown_of_the_credentials_is_never_what_they_are() {
        let credentials = Credentials {
            password: Some(Zeroizing::new("hunter2".into())),
            key_file: Some(Zeroizing::new(vec![1, 2, 3])),
        };
        let shown = format!("{credentials:?}");
        assert!(
            shown.contains("<hidden>") && !shown.contains("hunter2"),
            "{shown}"
        );
        assert_eq!(
            format!("{:?}", Credentials::default()),
            "Credentials { password: None, key_file: None }"
        );
    }

    #[test]
    fn a_key_file_is_a_mebibyte_at_most() {
        assert_eq!(MAX_KEY_FILE, 1_048_576);
    }

    #[test]
    fn nothing_given_is_empty() {
        assert!(Credentials::default().is_empty());
        assert!(Credentials::with_password("").is_empty());
        assert!(!Credentials::with_password("x").is_empty());
        let key = Credentials {
            password: None,
            key_file: Some(Zeroizing::new(vec![0])),
        };
        assert!(!key.is_empty());
    }
}
