//! An access point of the fake NetworkManager: what it announces about itself.

use zbus::interface;

pub struct AccessPoint {
    pub ssid: &'static [u8],
    pub strength: u8,
    pub rsn: u32,
}

#[interface(name = "org.freedesktop.NetworkManager.AccessPoint")]
impl AccessPoint {
    #[zbus(property)]
    fn ssid(&self) -> Vec<u8> {
        self.ssid.to_vec()
    }

    #[zbus(property)]
    fn strength(&self) -> u8 {
        self.strength
    }

    #[zbus(property)]
    fn flags(&self) -> u32 {
        1
    }

    #[zbus(property)]
    fn wpa_flags(&self) -> u32 {
        0
    }

    #[zbus(property)]
    fn rsn_flags(&self) -> u32 {
        self.rsn
    }

    #[zbus(property)]
    fn frequency(&self) -> u32 {
        5180
    }
}
