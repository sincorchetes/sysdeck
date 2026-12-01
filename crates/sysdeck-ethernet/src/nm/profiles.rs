//! The wired profiles NetworkManager has saved.

use super::*;
use crate::{
    model::Profile,
    parse::{MAX_PROFILES, Settings},
};

const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
pub(super) const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";

impl NetworkManager {
    /// The saved wired profiles. Saved profiles are a convenience, so what cannot be read
    /// only means an interface connects with a new one.
    pub(super) async fn profiles(&self) -> Vec<Profile> {
        let Ok(mut paths) = self.profile_paths().await else {
            return vec![];
        };
        paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        let mut found = Vec::new();
        for path in paths.iter().take(MAX_PROFILES) {
            if let Ok(settings) = self.settings_of(path.as_str()).await
                && let Some(profile) = parse::profile(path.as_str(), &settings)
            {
                found.push(profile);
            }
        }
        found
    }

    async fn profile_paths(&self) -> zbus::Result<Vec<OwnedObjectPath>> {
        self.proxy(SETTINGS_PATH, SETTINGS)
            .await?
            .call("ListConnections", &())
            .await
    }

    async fn settings_of(&self, path: &str) -> zbus::Result<Settings> {
        self.proxy(path, PROFILE)
            .await?
            .call("GetSettings", &())
            .await
    }
}
