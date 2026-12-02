//! The security sections of a new profile: what each kind of network needs NetworkManager
//! to be told about how it protects itself.

use std::collections::HashMap;

use rust_i18n::t;
use zbus::Variant;

use crate::model::{Secret, Security};

pub(super) type Section = HashMap<&'static str, Variant<'static>>;

/// The sections that make a profile secure, by name: none for an open network.
pub(super) fn sections(
    security: Security,
    password: Option<&Secret>,
) -> Result<Vec<(&'static str, Section)>, String> {
    let text = |value: &str| Variant::from(value.to_owned());
    let secret = || password.ok_or_else(|| t!("password_needed").into_owned());
    let wireless = match security {
        Security::Open => return Ok(vec![]),
        Security::Owe => Section::from([("key-mgmt", text("owe"))]),
        Security::Wpa | Security::Wpa2 => psk("wpa-psk", secret()?),
        Security::Wpa3 => psk("sae", secret()?),
        Security::Wep => Section::from([
            ("key-mgmt", text("none")),
            ("wep-key0", text(secret()?.expose())),
            // 1: the text is the key itself (hex or ASCII), not a phrase to derive one from.
            ("wep-key-type", Variant::from(1_u32)),
            ("wep-tx-keyidx", Variant::from(0_u32)),
            ("auth-alg", text("open")),
        ]),
        Security::Enterprise | Security::Wpa3Enterprise => {
            return Err(t!("unsupported_security").into());
        }
    };
    Ok(vec![("802-11-wireless-security", wireless)])
}

fn psk(key_management: &str, password: &Secret) -> Section {
    Section::from([
        ("key-mgmt", Variant::from(key_management.to_owned())),
        ("psk", Variant::from(password.expose().to_owned())),
    ])
}
