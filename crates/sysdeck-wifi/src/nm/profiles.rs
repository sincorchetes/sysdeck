//! The profiles NetworkManager has saved: which networks can be joined without a password.

use super::*;
use crate::parse::{MAX_PROFILES, Saved, Settings};

const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
pub(super) const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";

impl NetworkManager {
    /// The saved WiFi profiles, by the name of their network. Saved networks are a
    /// convenience, so what cannot be read (a profile that went away, or a refusal) only
    /// means those networks are not marked as saved.
    pub(super) async fn profiles(&self) -> HashMap<String, Saved> {
        let mut found = HashMap::new();
        let Ok(mut paths) = self.profile_paths().await else {
            return found;
        };
        paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        for path in paths.iter().take(MAX_PROFILES) {
            if let Ok(settings) = self.settings_of(path.as_str()).await
                && let Some((ssid, saved)) = parse::profile(path.as_str(), &settings)
            {
                found.entry(ssid).or_insert(saved);
            }
        }
        found
    }

    pub(super) async fn profile_paths(&self) -> zbus::Result<Vec<OwnedObjectPath>> {
        self.proxy(SETTINGS_PATH, SETTINGS)
            .await?
            .call("ListConnections", &())
            .await
    }

    pub(super) async fn settings_of(&self, path: &str) -> zbus::Result<Settings> {
        self.proxy(path, PROFILE)
            .await?
            .call("GetSettings", &())
            .await
    }
}
