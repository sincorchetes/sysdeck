//! Finding the devices that can be sent to: BlueZ's paired devices that say they take files
//! (the Object Push profile). Everything in the answer is untrusted: the devices choose their
//! names, so they are cleaned and bounded, and so is the number of devices.

use std::collections::HashMap;

use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy};

use super::{
    MAX_PEERS, Peer, Trouble,
    bus::{Service, trouble},
    valid_address,
};
use crate::model::clean;

const SERVICE: &str = "org.bluez";
const DEVICE: &str = "org.bluez.Device1";
/// Every object of BlueZ lives under here; one outside it is ignored.
const OBJECTS: &str = "/org/bluez/";
/// The Object Push profile: what a device that takes files says.
const OBJECT_PUSH: &str = "00001105-0000-1000-8000-00805f9b34fb";
/// The longest name shown.
const MAX_NAME: usize = 64;

type Properties = HashMap<String, OwnedVariant>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

pub(super) async fn devices(connection: &Connection) -> Result<Vec<Peer>, Trouble> {
    let manager = Proxy::new(
        connection,
        SERVICE,
        "/",
        "org.freedesktop.DBus.ObjectManager",
    )
    .await
    .map_err(|e| trouble(&e, Service::Bluez))?;
    let objects: Objects = manager
        .call("GetManagedObjects", &())
        .await
        .map_err(|e| trouble(&e, Service::Bluez))?;
    Ok(peers(&objects))
}

/// The paired devices that take files: the connected ones first, then by name.
fn peers(objects: &Objects) -> Vec<Peer> {
    let mut found: Vec<(bool, Peer)> = objects
        .iter()
        .filter(|(path, _)| path.as_str().starts_with(OBJECTS))
        .filter_map(|(_, interfaces)| peer(interfaces.get(DEVICE)?))
        .collect();
    found.sort_by(|(a_on, a), (b_on, b)| b_on.cmp(a_on).then_with(|| a.name.cmp(&b.name)));
    found.truncate(MAX_PEERS);
    found.into_iter().map(|(_, peer)| peer).collect()
}

fn peer(properties: &Properties) -> Option<(bool, Peer)> {
    let address = text(properties, "Address")?;
    if !flag(properties, "Paired") || !valid_address(address) || !takes_files(properties) {
        return None;
    }
    let name = text(properties, "Alias")
        .or_else(|| text(properties, "Name"))
        .unwrap_or(address);
    let name: String = clean(name).chars().take(MAX_NAME).collect();
    Some((
        flag(properties, "Connected"),
        Peer {
            address: address.to_owned(),
            name,
        },
    ))
}

fn takes_files(properties: &Properties) -> bool {
    properties
        .get("UUIDs")
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| Vec::<String>::try_from(value).ok())
        .is_some_and(|uuids| uuids.iter().any(|u| u.eq_ignore_ascii_case(OBJECT_PUSH)))
}

fn text<'a>(properties: &'a Properties, name: &str) -> Option<&'a str> {
    properties.get(name)?.downcast_ref::<&str>().ok()
}

fn flag(properties: &Properties, name: &str) -> bool {
    properties
        .get(name)
        .and_then(|value| value.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests;
