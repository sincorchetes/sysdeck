//! What the indicator of the bar needs while its menu is shut: the radio and the link of the
//! first Wi-Fi interface, and only the signals that can change them. The networks in range,
//! and the profile of each, are read when the menu is opened (see `snapshot`): an access point
//! announces its signal strength all the time, and reading everything for each of those would
//! keep the bar, NetworkManager and the bus busy for nothing.

use std::collections::HashMap;

use futures_util::{Stream, stream};
use zbus::{MatchRule, MessageStream, message::Type};

use super::{
    DEVICE, Failure, MANAGER, NetworkManager, PROPERTIES, QUEUED_SIGNALS, ROOT, SERVICE, failure,
};
use crate::{model::Snapshot, parse};

/// The interfaces whose properties are the radio and the link.
const WATCHED: [&str; 2] = [MANAGER, DEVICE];

impl NetworkManager {
    /// The radio and the first Wi-Fi interface, with no networks: a few calls, whatever the
    /// number of access points and of profiles.
    pub async fn status(&self) -> Result<Snapshot, Failure> {
        self.read_status().await.map_err(|e| failure(&e))
    }

    async fn read_status(&self) -> zbus::Result<Snapshot> {
        let radio = self.all(ROOT, MANAGER).await?;
        let interface = self.first_interface().await?;
        Ok(parse::snapshot(&radio, interface, vec![], &HashMap::new()))
    }

    /// One message for each change of the radio or of the state of a device, and for each
    /// device that comes or goes. Nothing of the access points, which announce their strength
    /// all the time, nor of the scans.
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
    let mut rules = vec![
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SERVICE)
            .interface(MANAGER)
            .build()?,
    ];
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
