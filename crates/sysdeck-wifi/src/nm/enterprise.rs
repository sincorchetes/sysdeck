//! The sections of a profile for a network that logs in (802.1X): how the network is
//! reached (`802-11-wireless-security`) and how to log in to it (`802-1x`).

use rust_i18n::t;
use zbus::Variant;

use super::{
    connect::{hidden, profile_with},
    security::Section,
    *,
};
use crate::{
    eap::{self, Eap, Method},
    model::Security,
};

/// `pmf` value that makes protected management frames required, which WPA3 asks for.
const PMF_REQUIRED: u32 = 3;

/// A file as NetworkManager is told about it: its URI as bytes, ending in NUL.
fn file(path: &str) -> Variant<'static> {
    let mut bytes = format!("file://{path}").into_bytes();
    bytes.push(0);
    Variant::from(bytes)
}

fn text(value: &str) -> Variant<'static> {
    Variant::from(value.to_owned())
}

/// The two sections, once the login has been checked again here: what comes from the
/// form is not trusted by the code that sends it.
pub(super) fn sections(
    security: Security,
    login: &Eap,
) -> Result<Vec<(&'static str, Section)>, String> {
    eap::validate(login).map_err(|_| t!("eap_invalid").into_owned())?;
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
        ("802-1x", login_section(login)),
    ])
}

fn login_section(login: &Eap) -> Section {
    let mut section = Section::from([
        (
            "eap",
            Variant::from(vec![login.method.nm_name().to_owned()]),
        ),
        ("identity", text(&login.identity)),
    ]);
    if !login.anonymous_identity.is_empty() {
        section.insert("anonymous-identity", text(&login.anonymous_identity));
    }
    if let Some(inner) = login.inner {
        section.insert("phase2-auth", text(inner.nm_name()));
    }
    if let Some(password) = &login.password {
        section.insert("password", text(password.expose()));
        // 0: the system keeps it in the profile, so nothing has to ask for it each time.
        section.insert("password-flags", Variant::from(0_u32));
    }
    if login.ca_certificate.is_empty() {
        section.insert("system-ca-certs", Variant::from(true));
    } else {
        section.insert("ca-cert", file(&login.ca_certificate));
    }
    if !login.domain_suffix.is_empty() {
        section.insert("domain-suffix-match", text(&login.domain_suffix));
    }
    if login.method == Method::Tls {
        section.insert("client-cert", file(&login.client_certificate));
        section.insert("private-key", file(&login.private_key));
        if let Some(password) = &login.key_password {
            section.insert("private-key-password", text(password.expose()));
            section.insert("private-key-password-flags", Variant::from(0_u32));
        }
    }
    section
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
        match target {
            Target::AccessPoint(path) => {
                let access_point = object(path)?;
                let announced = self
                    .all(access_point.as_str(), ACCESS_POINT)
                    .await
                    .map_err(|e| describe(&e))?;
                let profile = profile_with(&parse::raw_ssid(&announced), sections);
                self.add_and_activate(profile, interface, access_point)
                    .await
            }
            Target::Hidden(name) => {
                let profile = hidden(profile_with(name.as_bytes(), sections));
                let any = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
                self.add_and_activate(profile, interface, any).await
            }
        }
    }
}
