//! Joining a network, with a saved profile or by saving a new one, and forgetting one.

use rust_i18n::t;

use super::{profiles::PROFILE, *};
use crate::model::clean_name;

type Section = HashMap<&'static str, Variant<'static>>;
type NewProfile = HashMap<&'static str, Section>;

impl NetworkManager {
    /// Connects with a profile that exists. NetworkManager takes the request and does it
    /// in the background: whether it worked shows in the state of the interface.
    pub(super) async fn activate(&self, interface: &str, profile: &str) -> Result<(), String> {
        let (profile, interface) = (object(profile)?, object(interface)?);
        let any = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
        self.proxy(ROOT, MANAGER)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, OwnedObjectPath>("ActivateConnection", &(profile, interface, any))
            .await
            .map(|_| ())
            .map_err(|e| describe(&e))
    }

    /// Saves a new profile for the access point and connects with it. The name is read
    /// from the access point again, byte for byte, so the profile matches it exactly.
    pub(super) async fn join(
        &self,
        interface: &str,
        access_point: &str,
        security: Security,
        password: Option<&Secret>,
    ) -> Result<(), String> {
        let (interface, access_point) = (object(interface)?, object(access_point)?);
        let announced = self
            .all(access_point.as_str(), ACCESS_POINT)
            .await
            .map_err(|e| describe(&e))?;
        let profile = new_profile(&parse::raw_ssid(&announced), security, password)?;
        self.proxy(ROOT, MANAGER)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, (OwnedObjectPath, OwnedObjectPath)>(
                "AddAndActivateConnection",
                &(profile, interface, access_point),
            )
            .await
            .map(|_| ())
            .map_err(|e| describe(&e))
    }

    /// Saves a new profile for a network that does not announce its name and connects
    /// with it: there is no access point to name, so NetworkManager looks for it.
    pub(super) async fn join_hidden(
        &self,
        interface: &str,
        name: &str,
        security: Security,
        password: Option<&Secret>,
    ) -> Result<(), String> {
        let interface = object(interface)?;
        let profile = new_hidden_profile(name.as_bytes(), security, password)?;
        let any = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
        self.proxy(ROOT, MANAGER)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, (OwnedObjectPath, OwnedObjectPath)>(
                "AddAndActivateConnection",
                &(profile, interface, any),
            )
            .await
            .map(|_| ())
            .map_err(|e| describe(&e))
    }

    pub(super) async fn forget(&self, profile: &str) -> Result<(), String> {
        object(profile)?;
        self.call(profile, PROFILE, "Delete", None).await
    }
}

/// The settings of a new profile for a network with a hidden name: the same as any, marked
/// so that NetworkManager probes for the name instead of waiting to see it announced.
pub(super) fn new_hidden_profile(
    ssid: &[u8],
    security: Security,
    password: Option<&Secret>,
) -> Result<NewProfile, String> {
    let mut profile = new_profile(ssid, security, password)?;
    if let Some(wireless) = profile.get_mut("802-11-wireless") {
        wireless.insert("hidden", Variant::from(true));
    }
    Ok(profile)
}

/// The settings of a new profile. What needs a password and does not have one, and what
/// this panel cannot set up (WEP, a login), is an error and nothing is sent.
pub(super) fn new_profile(
    ssid: &[u8],
    security: Security,
    password: Option<&Secret>,
) -> Result<NewProfile, String> {
    let key_management = match security {
        Security::Open => None,
        Security::Wpa | Security::Wpa2 => Some("wpa-psk"),
        Security::Wpa3 => Some("sae"),
        Security::Wep | Security::Enterprise => return Err(t!("unsupported_security").into()),
    };
    let mut profile = NewProfile::new();
    profile.insert(
        "connection",
        Section::from([
            ("id", Variant::from(clean_name(ssid))),
            ("type", Variant::from("802-11-wireless".to_owned())),
        ]),
    );
    profile.insert(
        "802-11-wireless",
        Section::from([
            ("ssid", Variant::from(ssid.to_vec())),
            ("mode", Variant::from("infrastructure".to_owned())),
        ]),
    );
    if let Some(key_management) = key_management {
        let password = password.ok_or_else(|| t!("password_needed").into_owned())?;
        profile.insert(
            "802-11-wireless-security",
            Section::from([
                ("key-mgmt", Variant::from(key_management.to_owned())),
                ("psk", Variant::from(password.expose().to_owned())),
            ]),
        );
    }
    Ok(profile)
}
