//! Leaving the password of an imported VPN to the keyring.

use std::collections::HashMap;

use zbus::{OwnedVariant, Variant};

use super::Imported;

/// The flag of a secret that is asked for each time, and never kept.
const ASK_EACH_TIME: &str = "2";
/// The flag of a secret that an agent owns: asked of the agents, and handed to them to keep.
const AGENT_OWNED: &str = "1";

impl Imported {
    /// Makes the password of the VPN owned by an agent (the keyring of sysdeck) and not asked
    /// for each time: the first time the user types it, NetworkManager hands it to the agent,
    /// and the next time the agent gives it. If the keyring is locked, the user is asked, as
    /// before. A VPN with no password, and one whose file said to keep it, are left as they are.
    pub fn password_to_keyring(mut self) -> Self {
        let Some(data) = self
            .settings
            .get_mut("vpn")
            .and_then(|section| section.get_mut("data"))
        else {
            return self;
        };
        let Some(mut held) = data
            .try_clone()
            .ok()
            .and_then(|value| HashMap::<String, String>::try_from(value).ok())
        else {
            return self;
        };
        if held.get("password-flags").map(String::as_str) != Some(ASK_EACH_TIME) {
            return self;
        }
        held.insert("password-flags".into(), AGENT_OWNED.into());
        if let Ok(value) = OwnedVariant::try_from(Variant::from(held)) {
            *data = value;
        }
        self
    }
}

#[cfg(test)]
mod tests;
