//! The addresses a VPN has inside its network, from the IP configurations of its
//! active connection.

use super::*;
use crate::model::MAX_ADDRESSES;

const IP_CONFIGS: [&str; 2] = [
    "org.freedesktop.NetworkManager.IP4Config",
    "org.freedesktop.NetworkManager.IP6Config",
];

impl NetworkManager {
    /// What the active connection's IPv4 and IPv6 configurations say, IPv4 first. One that
    /// cannot be read (it can go away meanwhile) adds nothing.
    pub(super) async fn vpn_addresses(&self, active: &Properties) -> Vec<String> {
        let mut found = Vec::new();
        for path in parse::ip_config_paths(active) {
            let interface = if path.contains("/IP6Config/") {
                IP_CONFIGS[1]
            } else {
                IP_CONFIGS[0]
            };
            if object(&path).is_ok()
                && let Ok(config) = self.all(&path, interface).await
            {
                found.extend(parse::addresses(&config));
            }
        }
        found.truncate(MAX_ADDRESSES);
        found
    }
}
