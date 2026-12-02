//! Reading and saving the options of a VPN plugin, through the shared `vpn_options`.

use sysdeck_core::vpn_options::{self, Invalid, Options, OptionsError};

use super::*;

/// The sentence for a failed read or save.
fn explain(error: &OptionsError) -> String {
    match error {
        OptionsError::Bus(reason) => reason.clone(),
        OptionsError::NotPlugin => rust_i18n::t!("options_not_plugin").into_owned(),
        OptionsError::Invalid(Invalid::Key) => rust_i18n::t!("options_bad_key").into_owned(),
        OptionsError::Invalid(Invalid::Value) => rust_i18n::t!("options_bad_value").into_owned(),
        OptionsError::Invalid(Invalid::TooMany) => rust_i18n::t!("options_too_many").into_owned(),
        OptionsError::Invalid(Invalid::Duplicate) => {
            rust_i18n::t!("options_duplicate").into_owned()
        }
    }
}

impl NetworkManager {
    pub(super) async fn load_options(&self, profile: &str) -> Result<Options, String> {
        vpn_options::read(&self.connection, profile)
            .await
            .map_err(|e| explain(&e))
    }

    /// Saves the options and, if asked, connects the VPN again so they apply now. Options
    /// that cannot be saved are not activated.
    pub(super) async fn save_options(
        &self,
        profile: &str,
        options: &Options,
        reapply: bool,
    ) -> Result<(), String> {
        vpn_options::save(&self.connection, profile, options)
            .await
            .map_err(|e| explain(&e))?;
        if reapply {
            self.activate(profile).await
        } else {
            Ok(())
        }
    }
}
