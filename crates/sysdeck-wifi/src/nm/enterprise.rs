//! The sections of a profile for a network that logs in (802.1X): how the network is
//! reached (`802-11-wireless-security`) and how to log in to it (`802-1x`).

use rust_i18n::t;
use sysdeck_core::eap::{self, Eap, Method};
use zbus::Variant;

use super::{
    connect::{NewProfile, hidden, profile_with},
    security::Section,
    *,
};
use crate::model::Security;

/// `pmf` value that makes protected management frames required, which WPA3 asks for.
const PMF_REQUIRED: u32 = 3;

fn text(value: &str) -> Variant<'static> {
    Variant::from(value.to_owned())
}

/// The two sections, once the login has been checked again here: what comes from the
/// form is not trusted by the code that sends it.
pub(super) fn sections(
    security: Security,
    login: &Eap,
) -> Result<Vec<(&'static str, Section)>, String> {
    let values = eap::login_values(login).map_err(|_| t!("eap_invalid").into_owned())?;
    let suite_b = security == Security::Wpa3Enterprise;
    if suite_b && login.method != Method::Tls {
        return Err(t!("suite_b_needs_tls").into_owned());
    }
    let mut wireless = Section::from([(
        "key-mgmt",
        text(if suite_b {
            "wpa-eap-suite-b-192"
        } else {
            "wpa-eap"
        }),
    )]);
    if suite_b {
        wireless.insert("pmf", Variant::from(PMF_REQUIRED));
    }
    Ok(vec![
        ("802-11-wireless-security", wireless),
        ("802-1x", values.into_iter().collect()),
    ])
}

/// Where a network that logs in is: seen in the air, or named by the user because it
/// does not announce itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    AccessPoint(String),
    Hidden(String),
}

impl NetworkManager {
    /// Saves a new profile with the login and connects with it.
    pub(super) async fn join_enterprise(
        &self,
        interface: &str,
        target: &Target,
        security: Security,
        login: &Eap,
    ) -> Result<(), String> {
        let sections = sections(security, login)?;
        let user = own_user();
        match target {
            Target::AccessPoint(path) => {
                let access_point = object(path)?;
                let announced = self
                    .all(access_point.as_str(), ACCESS_POINT)
                    .await
                    .map_err(|e| describe(&e))?;
                let profile = profile_with(&parse::raw_ssid(&announced), sections);
                let profile = for_user(profile, user.as_deref());
                self.add_and_activate(profile, interface, access_point)
                    .await
            }
            Target::Hidden(name) => {
                let profile = hidden(profile_with(name.as_bytes(), sections));
                let profile = for_user(profile, user.as_deref());
                let any = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
                self.add_and_activate(profile, interface, any).await
            }
        }
    }
}

/// The longest name of a user that is put in a profile.
const MOST_USER: usize = 64;

/// The user of the TUI, as the session names them, if it is a plain name.
fn own_user() -> Option<String> {
    std::env::var("USER").ok().filter(|name| plain_user(name))
}

pub(super) fn plain_user(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MOST_USER
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// A login is the user's own: a profile with it is theirs alone to use, not one of the
/// system that every user of the machine could bring up in their name (finding A-59 of the
/// audit of 2026-12-29). Without a name for the user the profile stays of the system.
pub(super) fn for_user(mut profile: NewProfile, user: Option<&str>) -> NewProfile {
    if let (Some(user), Some(connection)) = (user, profile.get_mut("connection")) {
        connection.insert("permissions", Variant::from(vec![format!("user:{user}")]));
    }
    profile
}
