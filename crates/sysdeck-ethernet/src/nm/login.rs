//! Making a saved wired profile log in (802.1X), through the shared `eap`.

use sysdeck_core::eap::{self, Eap, LoginError};

use super::*;

/// The sentence for a failed save.
fn explain(error: &LoginError) -> String {
    match error {
        LoginError::Bus(reason) => reason.clone(),
        LoginError::WrongKind => rust_i18n::t!("settings_not_wired").into_owned(),
        LoginError::Invalid(eap::Invalid::NoUser) => rust_i18n::t!("eap_no_user").into_owned(),
        LoginError::Invalid(_) => rust_i18n::t!("eap_invalid").into_owned(),
    }
}

impl NetworkManager {
    /// Saves the login in the profile, which becomes the user's alone, and, if asked, connects
    /// with it again so it applies now. A login that cannot be saved is not activated.
    pub(super) async fn save_login(
        &self,
        interface: &str,
        profile: &str,
        login: &Eap,
        reapply: bool,
    ) -> Result<(), String> {
        eap::save_login(&self.connection, profile, login, eap::own_user().as_deref())
            .await
            .map_err(|e| explain(&e))?;
        if reapply {
            self.connect(interface, "", Some(profile)).await
        } else {
            Ok(())
        }
    }
}
