//! The mobile broadband profiles NetworkManager has saved, and making, changing and
//! deleting them, through the shared `gsm_profile`.

use sysdeck_core::{
    gsm_profile::{self, GsmError, GsmProfile, Invalid},
    netconf::{self, DeleteError, uuid_of},
};

use super::*;
use crate::model::Profile;

const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
/// Most saved profiles looked at: each one is a call.
const MAX_LOOKED_AT: usize = 512;
/// Most mobile broadband profiles kept.
const MAX_PROFILES: usize = 64;

/// The sentence for a failed read or save.
fn explain(error: &GsmError) -> String {
    let key = match error {
        GsmError::Bus(reason) => return reason.clone(),
        GsmError::WrongKind => "profile_not_gsm",
        GsmError::Invalid(Invalid::Name) => "profile_bad_name",
        GsmError::Invalid(Invalid::Apn) => "profile_bad_apn",
        GsmError::Invalid(Invalid::Username) => "profile_bad_text",
        GsmError::Invalid(Invalid::Password) => "profile_bad_text",
        GsmError::Invalid(Invalid::Pin) => "profile_bad_pin",
        GsmError::Invalid(Invalid::Number) => "profile_bad_number",
    };
    rust_i18n::t!(key).into_owned()
}

impl NetworkManager {
    /// The saved mobile broadband profiles. What cannot be read (a profile that went away,
    /// or a refusal) only means it is not listed.
    pub(super) async fn profiles(&self) -> Vec<Profile> {
        let mut found = Vec::new();
        let Ok(mut paths) = self.profile_paths().await else {
            return found;
        };
        paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        for path in paths.iter().take(MAX_LOOKED_AT) {
            if let Ok(settings) = self.settings_of(path.as_str()).await
                && let Some(gsm) = gsm_profile::read_profile(&settings)
            {
                found.push(Profile {
                    path: path.to_string(),
                    gsm,
                    uuid: uuid_of(&settings),
                });
            }
        }
        found.truncate(MAX_PROFILES);
        found
    }

    async fn profile_paths(&self) -> zbus::Result<Vec<OwnedObjectPath>> {
        self.proxy(NM, SETTINGS_PATH, SETTINGS)
            .await?
            .call("ListConnections", &())
            .await
    }

    async fn settings_of(&self, path: &str) -> zbus::Result<sysdeck_core::netconf::Settings> {
        self.proxy(NM, path, PROFILE)
            .await?
            .call("GetSettings", &())
            .await
    }

    pub(super) async fn load_profile(&self, path: &str) -> Result<GsmProfile, String> {
        gsm_profile::read(&self.connection, path)
            .await
            .map_err(|e| explain(&e))
    }

    pub(super) async fn create_profile(&self, profile: &GsmProfile) -> Result<(), String> {
        gsm_profile::create(&self.connection, profile)
            .await
            .map(|_| ())
            .map_err(|e| explain(&e))
    }

    pub(super) async fn save_profile(
        &self,
        path: &str,
        profile: &GsmProfile,
    ) -> Result<(), String> {
        gsm_profile::save(&self.connection, path, profile)
            .await
            .map_err(|e| explain(&e))
    }

    /// Deletes the profile only if it is still the one the user confirmed: the path can be
    /// handed out again, so the uuid is read again right before.
    pub(super) async fn delete_profile(&self, path: &str, uuid: &str) -> Result<(), String> {
        object(path)?;
        netconf::delete(&self.connection, path, uuid)
            .await
            .map_err(|error| match error {
                DeleteError::Changed => rust_i18n::t!("profile_changed").into_owned(),
                DeleteError::Bus(reason) => reason,
            })
    }
}
