//! The secrets of NetworkManager connections: one entry of kind `network` for each setting of
//! each connection, found by the UUID of the connection and the name of the setting.

use std::time::Instant;

use sysdeck_vault::{Entry, Kind};
use zeroize::Zeroizing;

use super::{Error, Fields, State};

/// The attribute that holds the UUID of the connection.
pub const UUID: &str = "uuid";
/// The attribute that holds the name of the setting (`802-11-wireless-security`, `vpn`).
pub const SETTING: &str = "setting";
/// The attribute that holds the name of the connection, for people to see.
pub const CONNECTION: &str = "connection";

fn is_for(entry: &Entry, uuid: &str, setting: Option<&str>) -> bool {
    entry.kind == Kind::Network
        && entry.attributes.get(UUID).is_some_and(|held| held == uuid)
        && setting.is_none_or(|name| {
            entry
                .attributes
                .get(SETTING)
                .is_some_and(|held| held == name)
        })
}

impl State {
    /// The secrets kept for a setting of a connection, as the text they were put in.
    pub fn network_find(
        &mut self,
        uuid: &str,
        setting: &str,
        now: Instant,
    ) -> Result<Option<Zeroizing<String>>, Error> {
        Ok(self
            .vault(now)?
            .entries()
            .iter()
            .find(|entry| is_for(entry, uuid, Some(setting)))
            .map(|entry| entry.secret.clone()))
    }

    /// Keeps `secrets` for a setting of a connection, in place of what was kept.
    pub fn network_put(
        &mut self,
        uuid: &str,
        setting: &str,
        connection: &str,
        secrets: Zeroizing<String>,
        unix: u64,
        now: Instant,
    ) -> Result<(), Error> {
        let held = self
            .vault(now)?
            .entries()
            .iter()
            .find(|entry| is_for(entry, uuid, Some(setting)))
            .map(|entry| entry.id.clone());
        let fields = Fields {
            name: format!("{connection} ({setting})"),
            attributes: [UUID, SETTING, CONNECTION]
                .into_iter()
                .map(str::to_owned)
                .zip([uuid, setting, connection].map(str::to_owned))
                .collect(),
            secret: secrets,
            notes: Zeroizing::default(),
        };
        match held {
            Some(id) => self.change(&id, fields, unix, now),
            None => self.add(Kind::Network, fields, unix, now).map(|_| ()),
        }
    }

    /// Forgets every secret kept for a connection; how many entries went.
    pub fn network_delete(&mut self, uuid: &str, now: Instant) -> Result<usize, Error> {
        let ids: Vec<String> = self
            .vault(now)?
            .entries()
            .iter()
            .filter(|entry| is_for(entry, uuid, None))
            .map(|entry| entry.id.clone())
            .collect();
        for id in &ids {
            self.delete(id, now)?;
        }
        Ok(ids.len())
    }
}
