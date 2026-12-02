//! The interfaces of the fake NetworkManager that say more than the generic device does.

use zbus::{OwnedObjectPath, interface};

use super::{ETH0, ETH1, PPPOE_PROFILE, path};

/// The connection of `ppp0`, which is of the profile `Movistar`.
pub struct PppConnection;

#[interface(name = "org.freedesktop.NetworkManager.Connection.Active")]
impl PppConnection {
    #[zbus(property)]
    fn connection(&self) -> OwnedObjectPath {
        path(PPPOE_PROFILE)
    }
}

/// The bridge `br0`, which has `eth1` in it.
pub struct Bridge;

#[interface(name = "org.freedesktop.NetworkManager.Device.Bridge")]
impl Bridge {
    #[zbus(property)]
    fn hw_address(&self) -> String {
        "AA:BB:CC:DD:EE:99".into()
    }

    #[zbus(property)]
    fn slaves(&self) -> Vec<OwnedObjectPath> {
        vec![path(ETH1)]
    }
}

/// The VLAN `eth0.10`, on `eth0`.
pub struct Vlan;

#[interface(name = "org.freedesktop.NetworkManager.Device.Vlan")]
impl Vlan {
    #[zbus(property)]
    fn hw_address(&self) -> String {
        "AA:BB:CC:DD:EE:01".into()
    }

    #[zbus(property)]
    fn vlan_id(&self) -> u32 {
        10
    }

    #[zbus(property)]
    fn parent(&self) -> OwnedObjectPath {
        path(ETH0)
    }
}
