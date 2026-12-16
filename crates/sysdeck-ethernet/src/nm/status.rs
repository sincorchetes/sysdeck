//! What the indicator of the bar needs while its menu is shut: which wired interfaces and
//! bonds there are and in what state, and only the signals that can change that. Their
//! addresses and profiles are read when the menu is opened (see `snapshot`): NetworkManager
//! announces the strength of every access point all the time, and reading everything for each
//! of those would keep the bar, NetworkManager and the bus busy for nothing.

use futures_util::{Stream, stream};
use zbus::{MatchRule, MessageStream, OwnedObjectPath, message::Type};

use super::{
    DEVICE, Failure, MANAGER, NetworkManager, PROPERTIES, QUEUED_SIGNALS, ROOT, SERVICE, failure,
};
use crate::{
    model::Snapshot,
    parse::{self, MAX_DEVICES, Properties},
};

impl NetworkManager {
    /// The wired interfaces and bonds with their state and no addresses, profiles or members:
    /// one reading of each device, whatever the number of profiles.
    pub async fn status(&self) -> Result<Snapshot, Failure> {
        self.read_status().await.map_err(|e| failure(&e))
    }

    async fn read_status(&self) -> zbus::Result<Snapshot> {
        let manager = self.proxy(ROOT, MANAGER).await?;
        let devices: Vec<OwnedObjectPath> = manager.call("GetDevices", &()).await?;
        let mut links = Vec::new();
        for path in devices.iter().take(MAX_DEVICES) {
            // A device can vanish between the list and the reading of it.
            let Ok(device) = self.all(path.as_str(), DEVICE).await else {
                continue;
            };
            links.extend(parse::link(path.as_str(), &device, &Properties::new()));
        }
        Ok(Snapshot { links })
    }

    /// One message for each device that comes or goes and for each change of the state of
    /// one. Nothing of the access points, which announce their strength all the time, nor of
    /// the scans.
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
    Ok(vec![
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SERVICE)
            .interface(MANAGER)
            .build()?,
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SERVICE)
            .interface(PROPERTIES)
            .member("PropertiesChanged")
            .arg(0, DEVICE)
            .build()?,
    ])
}

#[cfg(test)]
mod tests;
