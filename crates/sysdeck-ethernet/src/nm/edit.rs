//! Reading and saving the IPv4 settings of a profile, through the shared `netconf`.

use sysdeck_core::netconf::{self, ClientError, EditError, IpConfig};

use super::*;

/// The sentence for a failed read or save.
fn explain(error: &ClientError) -> String {
    match error {
        ClientError::Bus(reason) => reason.clone(),
        ClientError::Edit(EditError::NeedsLogin) => rust_i18n::t!("needs_login").into_owned(),
        ClientError::Edit(EditError::Invalid(_)) => rust_i18n::t!("not_valid").into_owned(),
    }
}

impl NetworkManager {
    pub(super) async fn load(&self, profile: &str) -> Result<IpConfig, String> {
        netconf::read(&self.connection, profile)
            .await
            .map_err(|e| explain(&e))
    }

    /// Saves the profile and, if asked, activates it again so the settings apply now. A
    /// profile that cannot be saved is not activated.
    pub(super) async fn save(
        &self,
        interface: &str,
        profile: &str,
        ip: &IpConfig,
        reapply: bool,
    ) -> Result<(), String> {
        netconf::save(&self.connection, profile, ip)
            .await
            .map_err(|e| explain(&e))?;
        if reapply {
            self.connect(interface, "", Some(profile)).await
        } else {
            Ok(())
        }
    }
}
