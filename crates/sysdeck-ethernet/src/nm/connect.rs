//! Connecting an interface, with a saved profile or with a new one.

use super::*;
use crate::model::clean;

type Section = HashMap<&'static str, Variant<'static>>;
type NewProfile = HashMap<&'static str, Section>;

impl NetworkManager {
    /// NetworkManager takes the request and does it in the background: whether it worked
    /// shows in the state of the interface.
    pub(super) async fn connect(
        &self,
        interface: &str,
        name: &str,
        profile: Option<&str>,
    ) -> Result<(), String> {
        // A bond that has no device yet is activated with no device: NetworkManager makes it.
        let interface = match (interface.is_empty(), profile) {
            (true, Some(_)) => ObjectPath::try_from("/").map_err(|e| e.to_string())?,
            _ => object(interface)?,
        };
        let any = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
        let manager = self.proxy(ROOT, MANAGER).await.map_err(|e| describe(&e))?;
        let reply = match profile {
            Some(profile) => manager
                .call::<_, _, OwnedObjectPath>(
                    "ActivateConnection",
                    &(object(profile)?, interface, any),
                )
                .await
                .map(|_| ()),
            None => manager
                .call::<_, _, (OwnedObjectPath, OwnedObjectPath)>(
                    "AddAndActivateConnection",
                    &(new_profile(name), interface, any),
                )
                .await
                .map(|_| ()),
        };
        reply.map_err(|e| describe(&e))
    }
}

/// A profile tied to the interface by name, that takes whatever the network gives.
pub(super) fn new_profile(name: &str) -> NewProfile {
    let name = clean(name);
    NewProfile::from([
        (
            "connection",
            Section::from([
                ("id", Variant::from(name.clone())),
                ("type", Variant::from("802-3-ethernet".to_owned())),
                ("interface-name", Variant::from(name)),
            ]),
        ),
        ("802-3-ethernet", Section::new()),
    ])
}
