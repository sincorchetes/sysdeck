//! Joining a network, with a saved profile or by saving a new one, and forgetting one.

use sysdeck_core::netconf::DeleteError;

use super::*;
use crate::model::clean_name;

pub(super) use super::security::Section;
pub(super) type NewProfile = HashMap<&'static str, Section>;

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
        keep: bool,
    ) -> Result<(), String> {
        let access_point = object(access_point)?;
        let announced = self
            .all(access_point.as_str(), ACCESS_POINT)
            .await
            .map_err(|e| describe(&e))?;
        let profile = new_profile(&parse::raw_ssid(&announced), security, password, keep)?;
        self.add_and_activate(profile, interface, access_point)
            .await
    }

    /// Saves a new profile for a network that does not announce its name and connects
    /// with it: there is no access point to name, so NetworkManager looks for it.
    pub(super) async fn join_hidden(
        &self,
        interface: &str,
        name: &str,
        security: Security,
        password: Option<&Secret>,
        keep: bool,
    ) -> Result<(), String> {
        let profile = new_hidden_profile(name.as_bytes(), security, password, keep)?;
        let any = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
        self.add_and_activate(profile, interface, any).await
    }

    /// Hands NetworkManager a profile to save and connect with. It takes the request and
    /// does it in the background: whether it worked shows in the state of the interface.
    pub(super) async fn add_and_activate(
        &self,
        profile: NewProfile,
        interface: &str,
        specific: ObjectPath<'_>,
    ) -> Result<(), String> {
        let interface = object(interface)?;
        self.proxy(ROOT, MANAGER)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, (OwnedObjectPath, OwnedObjectPath)>(
                "AddAndActivateConnection",
                &(profile, interface, specific),
            )
            .await
            .map(|_| ())
            .map_err(|e| describe(&e))
    }

    /// Deletes the profile, but only if it is still the one the user confirmed: the path
    /// can be handed out again, so the uuid is read again right before.
    pub(super) async fn forget(&self, profile: &str, uuid: &str) -> Result<(), String> {
        object(profile)?;
        sysdeck_core::netconf::delete(&self.connection, profile, uuid)
            .await
            .map_err(|error| match error {
                DeleteError::Changed => rust_i18n::t!("profile_changed").into_owned(),
                DeleteError::Bus(reason) => reason,
            })
    }
}

/// Marks a profile as being of a network with a hidden name, so that NetworkManager probes
/// for the name instead of waiting to see it announced.
pub(super) fn hidden(mut profile: NewProfile) -> NewProfile {
    if let Some(wireless) = profile.get_mut("802-11-wireless") {
        wireless.insert("hidden", Variant::from(true));
    }
    profile
}

/// The settings of a new profile for a network with a hidden name.
pub(super) fn new_hidden_profile(
    ssid: &[u8],
    security: Security,
    password: Option<&Secret>,
    keep: bool,
) -> Result<NewProfile, String> {
    new_profile(ssid, security, password, keep).map(hidden)
}

/// The settings of a new profile. What needs a password and does not have one, and a login
/// (which has its own form), is an error and nothing is sent. With `keep` the password is
/// left for the keyring and is not written in the profile.
pub(super) fn new_profile(
    ssid: &[u8],
    security: Security,
    password: Option<&Secret>,
    keep: bool,
) -> Result<NewProfile, String> {
    let sections = super::security::sections(security, password, keep)?;
    Ok(profile_with(ssid, sections))
}

/// A profile for the name, with the sections that secure it.
pub(super) fn profile_with(ssid: &[u8], sections: Vec<(&'static str, Section)>) -> NewProfile {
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
    profile.extend(sections);
    profile
}
