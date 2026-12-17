//! A secret as the specification carries it: `(session, parameters, value, content_type)`. This
//! is the one place where a secret is in a message; what comes in is moved into memory that is
//! wiped, and checked before it is kept.

use sysdeck_core::keyring::pipe::MAX_SECRET;
use zbus::OwnedObjectPath;
use zeroize::Zeroizing;

use super::{Context, entries::View, error::Failure};

/// The type `(oayays)` of the specification.
pub type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

/// A secret that a program sent, as text, in memory that is wiped.
pub struct Incoming {
    pub session: OwnedObjectPath,
    pub value: Zeroizing<String>,
    pub content_type: String,
}

/// Checks what a program sent: not longer than a secret of the vault, and text. What is not
/// text is refused (see the record): nothing here can keep it.
pub fn receive(secret: Secret) -> Result<Incoming, Failure> {
    let (session, parameters, value, content_type) = secret;
    let value = Zeroizing::new(value);
    drop(Zeroizing::new(parameters));
    if value.len() > MAX_SECRET {
        return Err(Failure::InvalidArgs("not allowed: secret".into()));
    }
    let text = std::str::from_utf8(&value)
        .map_err(|_| Failure::InvalidArgs("not allowed: the secret is not text".into()))?;
    Ok(Incoming {
        session,
        value: Zeroizing::new(text.to_owned()),
        content_type,
    })
}

impl Context {
    /// The secret of an item for a session of `sender`. The program was let in already; the
    /// session is checked here, and the entry must be one that the Secret Service shows.
    pub fn secret_for(
        &self,
        sender: &str,
        session: &OwnedObjectPath,
        id: &str,
    ) -> Result<Secret, Failure> {
        self.sessions.check(session.as_str(), sender)?;
        let (view, secret) = self.shared.with(|state, now| {
            let view = View::of(state.shared_entry(id)?);
            Ok::<_, crate::state::Error>((view, state.secret(id, now)?))
        })?;
        Ok((
            session.clone(),
            Vec::new(),
            secret.as_bytes().to_vec(),
            view.content_type,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret_service::object;

    fn secret(value: &[u8]) -> Secret {
        (
            object("/org/freedesktop/secrets/session/s1"),
            vec![1, 2],
            value.to_vec(),
            "text/plain".to_owned(),
        )
    }

    #[test]
    fn text_is_taken_with_its_content_type() {
        let got = receive(secret(b"hunter2")).unwrap();
        assert_eq!(got.value.as_str(), "hunter2");
        assert_eq!(got.content_type, "text/plain");
        assert_eq!(got.session.as_str(), "/org/freedesktop/secrets/session/s1");
    }

    #[test]
    fn what_is_not_text_is_refused() {
        assert!(receive(secret(&[0xff, 0xfe])).is_err());
        assert!(receive(secret(b"")).is_ok());
    }

    #[test]
    fn a_secret_is_the_most_of_the_vault_and_no_more() {
        assert!(receive(secret(&vec![b'a'; MAX_SECRET])).is_ok());
        assert!(receive(secret(&vec![b'a'; MAX_SECRET + 1])).is_err());
    }
}
