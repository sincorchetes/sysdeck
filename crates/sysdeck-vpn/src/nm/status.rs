//! What the indicator of the bar needs while its menu is shut: whether a VPN is saved and
//! whether one is up, and only the signals that can change that. The profiles, one call each,
//! are read when the menu is opened (see `snapshot`); Wi-Fi access points announce their
//! strength all the time, and reading everything for each of those would keep the bar,
//! NetworkManager and the bus busy for nothing.

use futures_util::{Stream, stream};
use zbus::{MatchRule, MessageStream, OwnedObjectPath, message::Type};

use super::{
    ACTIVE, Failure, MANAGER, NetworkManager, PROPERTIES, QUEUED_SIGNALS, ROOT, SERVICE, SETTINGS,
    SETTINGS_PATH, VPN_CONNECTION, failure,
};
use crate::{
    model::Status,
    parse::{self, MAX_ACTIVE, MAX_PROFILES},
};

/// The interfaces whose properties are the connections that are up and their state.
const WATCHED: [&str; 3] = [MANAGER, ACTIVE, VPN_CONNECTION];
/// The interfaces that announce with signals of their own: profiles saved and deleted, VPNs
/// changing state.
const ANNOUNCING: [&str; 3] = [MANAGER, SETTINGS, VPN_CONNECTION];

impl NetworkManager {
    /// Whether a VPN is up, or `None` when none is saved. The connections that are up are
    /// enough when there is one; the profiles are looked through, until the first VPN, only
    /// when there is none.
    pub async fn status(&self) -> Result<Option<Status>, Failure> {
        self.read_status().await.map_err(|e| failure(&e))
    }

    async fn read_status(&self) -> zbus::Result<Option<Status>> {
        let manager = self.all(ROOT, MANAGER).await?;
        let (mut any, mut up) = (false, false);
        for path in parse::paths(&manager, "ActiveConnections", MAX_ACTIVE) {
            if let Ok(properties) = self.all(&path, ACTIVE).await
                && let Some((_, _, state)) = parse::active(&path, &properties)
            {
                (any, up) = (true, up || state.is_up());
            }
        }
        if any || self.vpn_is_saved().await? {
            Ok(Some(Status { up }))
        } else {
            Ok(None)
        }
    }

    async fn vpn_is_saved(&self) -> zbus::Result<bool> {
        let paths: Vec<OwnedObjectPath> = self
            .proxy(SETTINGS_PATH, SETTINGS)
            .await?
            .call("ListConnections", &())
            .await?;
        for path in paths.iter().take(MAX_PROFILES) {
            if let Ok(settings) = self.settings_of(path.as_str()).await
                && parse::profile(path.as_str(), &settings).is_some()
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// One message for each connection that comes or goes, changes state or is a VPN
    /// changing state, and for each profile saved or deleted. Nothing of the access points,
    /// which announce their strength all the time, nor of the devices.
    pub async fn status_changes(
        &self,
    ) -> zbus::Result<impl Stream<Item = zbus::Result<zbus::Message>> + use<>> {
        let mut streams = Vec::new();
        for rule in status_rules()? {
            streams.push(
                MessageStream::for_match_rule(rule, &self.connection, Some(QUEUED_SIGNALS)).await?,
            );
        }
        Ok(stream::select_all(streams))
    }
}

fn status_rules() -> zbus::Result<Vec<MatchRule<'static>>> {
    let mut rules = Vec::new();
    for interface in ANNOUNCING {
        rules.push(
            MatchRule::builder()
                .msg_type(Type::Signal)
                .sender(SERVICE)
                .interface(interface)
                .build()?,
        );
    }
    for interface in WATCHED {
        rules.push(
            MatchRule::builder()
                .msg_type(Type::Signal)
                .sender(SERVICE)
                .interface(PROPERTIES)
                .member("PropertiesChanged")
                .arg(0, interface)
                .build()?,
        );
    }
    Ok(rules)
}

#[cfg(test)]
mod tests;
