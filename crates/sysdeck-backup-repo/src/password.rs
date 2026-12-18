//! The password of a repository, as a value that keeps itself out of logs.

use crate::{error::RepoError, limits::MAX_PASSWORD_BYTES};
use std::fmt;
use zeroize::Zeroizing;

/// The password of a repository, given from memory (never the environment or a command line).
///
/// `Debug` prints `<hidden>`, there is no `Display`, no `Clone` and no `serde`; the bytes are
/// wiped when the value is dropped. **Accepted limit:** the library that opens the repository
/// takes the password as a plain `String` and does not wipe its own copy (`docs/design/backups.md`,
/// "Built / Verified, step 1"); only the copy held here is wiped.
pub struct Password(Zeroizing<String>);

impl Password {
    /// A password of one to [`MAX_PASSWORD_BYTES`] bytes with no NUL.
    pub fn new(text: String) -> Result<Self, RepoError> {
        let text = Zeroizing::new(text);
        if text.is_empty() || text.len() > MAX_PASSWORD_BYTES {
            return Err(RepoError::InvalidInput("password is empty or too long"));
        }
        if text.contains('\0') {
            return Err(RepoError::InvalidInput("password has a NUL"));
        }
        Ok(Self(text))
    }

    /// For the implementation that hands it to the library; nowhere else.
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(<hidden>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_never_shows_the_password() {
        let password = Password::new("correct horse".into()).unwrap();
        assert_eq!(format!("{password:?}"), "Password(<hidden>)");
        assert_eq!(format!("{password:#?}"), "Password(<hidden>)");
        assert_eq!(password.expose(), "correct horse");
    }

    #[test]
    fn bounds_and_nul_are_checked() {
        assert!(Password::new(String::new()).is_err());
        assert!(Password::new("a".repeat(MAX_PASSWORD_BYTES)).is_ok());
        assert!(Password::new("a".repeat(MAX_PASSWORD_BYTES + 1)).is_err());
        assert!(Password::new("a\0b".into()).is_err());
    }
}
