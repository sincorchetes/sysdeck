//! Saving a login into a wired profile, and whose a profile with a login is.

use std::collections::HashMap;

use zbus::{Connection, OwnedVariant, Variant};

use super::{Eap, Invalid, login_values};
use crate::{
    behavior::{ProfileError, text},
    netconf::client::{bus, proxy, settings_of, with_secrets},
};

/// The longest name of a user that is put in a profile.
const MOST_USER: usize = 64;

/// Why the login of a profile cannot be saved.
pub type LoginError = ProfileError<Invalid>;

/// The user of the program, as the session names them, if it is a plain name. Never root: a
/// login is a person's, and the dashboard of root is nobody's session to save it in.
pub fn own_user() -> Option<String> {
    user_named(
        rustix::process::getuid().is_root(),
        std::env::var("USER").ok(),
    )
}

/// The name a profile may be made the user's with: a plain one, and none for root.
pub fn user_named(root: bool, name: Option<String>) -> Option<String> {
    name.filter(|name| !root && plain_user(name))
}

/// A name that can go in `connection.permissions`: letters, digits, `_`, `-` and `.`, bounded.
pub fn plain_user(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MOST_USER
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// What `connection.permissions` says for a profile that is `user`'s alone.
pub fn of_user(user: &str) -> Vec<String> {
    vec![format!("user:{user}")]
}

/// Makes the saved wired profile log in with `login`, replacing any login it had and
/// leaving the rest of it (and the secrets of its other sections) as it is. The profile becomes
/// `user`'s alone: the password is kept by the system in it, so a profile that every user of the
/// machine may bring up would let each of them log in to the network as this user (finding S-06
/// of the audit of 2026-12-30; A-59 did it for Wi-Fi). With no plain name for the user the login
/// is not saved.
pub async fn save_login(
    connection: &Connection,
    profile: &str,
    login: &Eap,
    user: Option<&str>,
) -> Result<(), LoginError> {
    let values = login_values(login).map_err(LoginError::Invalid)?;
    let user = user
        .filter(|name| plain_user(name))
        .ok_or(LoginError::Invalid(Invalid::NoUser))?;
    let proxy = proxy(connection, profile).await?;
    let current = settings_of(&proxy).await?;
    if text(&current, "connection", "type") != Some("802-3-ethernet") {
        return Err(LoginError::WrongKind);
    }
    // The secrets of the old login are not wanted back: the new section carries its own.
    let mut settings = with_secrets(&proxy, current).await?;
    let owned = |value: Variant<'_>| {
        value
            .try_to_owned()
            .map_err(|e| LoginError::Bus(e.to_string()))
    };
    let mut section = HashMap::new();
    for (key, value) in values {
        section.insert(key.to_owned(), owned(value)?);
    }
    settings.insert("802-1x".into(), section);
    let permissions: OwnedVariant = owned(Variant::from(of_user(user)))?;
    settings
        .entry("connection".into())
        .or_default()
        .insert("permissions".into(), permissions);
    proxy
        .call::<_, _, ()>("Update", &(settings,))
        .await
        .map_err(|e| LoginError::from(bus(&e)))
}
