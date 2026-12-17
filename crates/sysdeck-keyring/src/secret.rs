//! A secret that is typed or read: wiped when it is dropped, and never printed.

use zeroize::Zeroizing;

#[derive(Clone, PartialEq, Eq, Default)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(text: impl Into<String>) -> Self {
        Self(Zeroizing::new(text.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_holds_the_text_and_never_shows_it() {
        let secret = Secret::new("hunter2");
        assert_eq!(secret.as_str(), "hunter2");
        assert_eq!(Secret::default().as_str(), "");
        assert_eq!(format!("{secret:?}"), "Secret(..)");
    }
}
