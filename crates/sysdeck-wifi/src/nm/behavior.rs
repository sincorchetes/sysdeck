//! Reading and saving how a saved network behaves, through the shared `wifi_settings`.

use sysdeck_core::wifi_settings::{self, Invalid, SettingsError, WifiSettings};

use super::*;

/// The sentence for a failed read or save.
fn explain(error: &SettingsError) -> String {
    match error {
        SettingsError::Bus(reason) => reason.clone(),
        SettingsError::WrongKind => rust_i18n::t!("settings_not_wifi").into_owned(),
        SettingsError::Invalid(Invalid::Priority) => {
            rust_i18n::t!("settings_bad_priority").into_owned()
        }
        SettingsError::Invalid(_) => rust_i18n::t!("settings_bad_address").into_owned(),
    }
}

impl NetworkManager {
    pub(super) async fn load_settings(&self, profile: &str) -> Result<WifiSettings, String> {
        wifi_settings::read(&self.connection, profile)
            .await
            .map_err(|e| explain(&e))
    }

    /// Saves the settings and, if asked, connects with the profile again so they apply
    /// now. Settings that cannot be saved are not activated.
    pub(super) async fn save_settings(
        &self,
        interface: &str,
        profile: &str,
        settings: &WifiSettings,
        reapply: bool,
    ) -> Result<(), String> {
        wifi_settings::save(&self.connection, profile, settings)
            .await
            .map_err(|e| explain(&e))?;
        if reapply {
            self.activate(interface, profile).await
        } else {
            Ok(())
        }
    }
}
