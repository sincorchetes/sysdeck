//! What the vault keeps: entries, each with a kind, a name, attributes, a secret and notes. An
//! entry is checked before it is kept and again when it is read, so that what the file says is
//! no more than what a caller could have asked.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::{limits::*, totp};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A password of a site or a program: user name and address in the attributes.
    Password,
    /// Any other secret.
    Secret,
    /// A one-time code: the secret is an `otpauth://totp/` address.
    Totp,
    /// The secret of a network of NetworkManager: its UUID and setting in the attributes.
    Network,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// 32 hexadecimal digits, made when it is added.
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub attributes: BTreeMap<String, String>,
    pub secret: Zeroizing<String>,
    pub notes: Zeroizing<String>,
    /// Seconds since 1970, as the caller gave them.
    pub created: u64,
    pub changed: u64,
}

/// Why an entry is not taken, by the part that is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    Id,
    Name,
    Attributes,
    Secret,
    Notes,
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Entry")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("attributes", &self.attributes)
            .field("secret", &"<hidden>")
            .field("notes", &"<hidden>")
            .finish()
    }
}

fn is_text(text: &str, most: usize) -> bool {
    text.len() <= most && !text.chars().any(char::is_control)
}

fn is_attribute_name(name: &str) -> bool {
    (1..=MAX_ATTRIBUTE_NAME).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

/// An id: 32 digits of hexadecimal.
pub fn is_id(id: &str) -> bool {
    id.len() == 32
        && id
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

impl Kind {
    /// The word a caller says for the kind.
    pub fn name(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Secret => "secret",
            Self::Totp => "totp",
            Self::Network => "network",
        }
    }

    /// The kind that `name` says, if it says one.
    pub fn parse(name: &str) -> Option<Self> {
        [Self::Password, Self::Secret, Self::Totp, Self::Network]
            .into_iter()
            .find(|kind| kind.name() == name)
    }
}

impl Entry {
    /// An entry that is to be added: with no id and no times yet.
    pub fn new(kind: Kind, name: &str, secret: &str) -> Self {
        Self {
            id: String::new(),
            kind,
            name: name.to_owned(),
            attributes: BTreeMap::new(),
            secret: Zeroizing::new(secret.to_owned()),
            notes: Zeroizing::new(String::new()),
            created: 0,
            changed: 0,
        }
    }

    /// Whether everything in the entry is within the limits. A one-time code has to be a code
    /// that can be made, so that a vault never holds one that cannot.
    pub fn check(&self) -> Result<(), Invalid> {
        if !is_id(&self.id) {
            return Err(Invalid::Id);
        }
        self.check_content()
    }

    /// The same, without the id, for an entry that is not added yet.
    pub(crate) fn check_content(&self) -> Result<(), Invalid> {
        if self.name.is_empty() || !is_text(&self.name, MAX_NAME) {
            return Err(Invalid::Name);
        }
        let attributes_ok = self.attributes.len() <= MAX_ATTRIBUTES
            && self.attributes.iter().all(|(name, value)| {
                is_attribute_name(name) && is_text(value, MAX_ATTRIBUTE_VALUE)
            });
        if !attributes_ok {
            return Err(Invalid::Attributes);
        }
        if self.secret.len() > MAX_SECRET
            || self.secret.chars().any(|c| c.is_control() && c != '\n')
        {
            return Err(Invalid::Secret);
        }
        if self.kind == Kind::Totp && self.totp().is_err() {
            return Err(Invalid::Secret);
        }
        if self.notes.len() > MAX_NOTES
            || self
                .notes
                .chars()
                .any(|c| c.is_control() && !"\n\t".contains(c))
        {
            return Err(Invalid::Notes);
        }
        Ok(())
    }

    /// The code of a `Totp` entry: its secret is an `otpauth://totp/` address, or just the secret
    /// in base32 with what is usual.
    pub fn totp(&self) -> Result<totp::Totp, totp::Error> {
        if self.secret.to_ascii_lowercase().starts_with("otpauth:") {
            totp::otpauth::parse(&self.secret).map(|(code, _)| code)
        } else {
            totp::Totp::from_base32(&self.secret)
        }
    }
}

#[cfg(test)]
mod tests;
