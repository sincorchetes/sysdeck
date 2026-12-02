//! Reading and saving how a saved wired profile behaves, through the shared
//! `wired_settings`.

use sysdeck_core::wired_settings::{self, Invalid, SettingsError, WiredSettings};

use super::*;

/// The sentence for a failed read or save.
fn explain(error: &SettingsError) -> String {
    let key = match error {
        SettingsError::Bus(reason) => return reason.clone(),
        SettingsError::WrongKind => "settings_not_wired",
        SettingsError::Invalid(Invalid::Priority) => "settings_bad_priority",
        SettingsError::Invalid(Invalid::Mac) => "settings_bad_address",
        SettingsError::Invalid(Invalid::Mtu) => "settings_bad_mtu",
        SettingsError::Invalid(Invalid::Speed) => "settings_bad_speed",
    };
    rust_i18n::t!(key).into_owned()
}

impl NetworkManager {
    pub(super) async fn load_settings(&self, profile: &str) -> Result<WiredSettings, String> {
        wired_settings::read(&self.connection, profile)
            .await
            .map_err(|e| explain(&e))
    }

    /// Saves the settings and, if asked, connects with the profile again so they apply
    /// now. Settings that cannot be saved are not activated.
    pub(super) async fn save_settings(
        &self,
        interface: &str,
        profile: &str,
        settings: &WiredSettings,
        reapply: bool,
    ) -> Result<(), String> {
        wired_settings::save(&self.connection, profile, settings)
            .await
            .map_err(|e| explain(&e))?;
        if reapply {
            self.connect(interface, "", Some(profile)).await
        } else {
            Ok(())
        }
    }
}
