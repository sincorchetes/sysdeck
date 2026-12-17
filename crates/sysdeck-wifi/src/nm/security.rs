//! The security sections of a new profile: what each kind of network needs NetworkManager
//! to be told about how it protects itself.

use std::collections::HashMap;

use rust_i18n::t;
use zbus::Variant;

use crate::model::{Secret, Security};

pub(super) type Section = HashMap<&'static str, Variant<'static>>;

/// The sections that make a profile secure, by name: none for an open network.
///
/// With `keep` the password is **owned by an agent** (flag 1): NetworkManager hands it to the
/// agents to keep, and the keyring of sysdeck keeps it, so it is not in a file that root reads.
pub(super) fn sections(
    security: Security,
    password: Option<&Secret>,
    keep: bool,
) -> Result<Vec<(&'static str, Section)>, String> {
    let text = |value: &str| Variant::from(value.to_owned());
    let secret = || password.ok_or_else(|| t!("password_needed").into_owned());
    let wireless = match security {
        Security::Open => return Ok(vec![]),
        Security::Owe => Section::from([("key-mgmt", text("owe"))]),
        Security::Wpa | Security::Wpa2 => psk("wpa-psk", secret()?, keep),
        Security::Wpa3 => psk("sae", secret()?, keep),
        Security::Wep => Section::from([
            ("key-mgmt", text("none")),
            ("wep-key0", text(secret()?.expose())),
            // 1: the text is the key itself (hex or ASCII), not a phrase to derive one from.
            ("wep-key-type", Variant::from(1_u32)),
            ("wep-tx-keyidx", Variant::from(0_u32)),
            ("auth-alg", text("open")),
            ("wep-key-flags", Variant::from(flags(keep))),
        ]),
        Security::Enterprise | Security::Wpa3Enterprise => {
            return Err(t!("unsupported_security").into());
        }
    };
    Ok(vec![("802-11-wireless-security", wireless)])
}

fn psk(key_management: &str, password: &Secret, keep: bool) -> Section {
    Section::from([
        ("key-mgmt", Variant::from(key_management.to_owned())),
        ("psk", Variant::from(password.expose().to_owned())),
        ("psk-flags", Variant::from(flags(keep))),
    ])
}

/// What NetworkManager is told about who owns a secret: 0, the profile; 1, an agent.
fn flags(keep: bool) -> u32 {
    u32::from(keep)
}
