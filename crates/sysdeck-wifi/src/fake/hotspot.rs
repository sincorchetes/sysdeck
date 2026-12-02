//! The connection of the hotspot of this machine, when the fake NetworkManager has one up.

use zbus::interface;

pub struct HotspotConnection;

#[interface(name = "org.freedesktop.NetworkManager.Connection.Active")]
impl HotspotConnection {
    #[zbus(property)]
    fn id(&self) -> String {
        crate::model::HOTSPOT_ID.into()
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        2
    }
}
