//! Using the network of a phone that is paired and offers it (tethering).

use super::*;

const BLUETOOTH: &str = "org.freedesktop.NetworkManager.Device.Bluetooth";
/// What NetworkManager calls the device type of a paired Bluetooth device.
const TYPE_BLUETOOTH: u32 = 5;

impl Network<'_> {
    /// Connects to the network of the device with this address, or disconnects from it.
    /// NetworkManager brings it up with an address from the phone.
    pub async fn use_network(&self, address: &str, name: &str, on: bool) -> Result<(), String> {
        let bytes = parse_address(address).ok_or_else(|| t!("bad_address").into_owned())?;
        let device = self
            .bluetooth_device(address)
            .await?
            .ok_or_else(|| t!("no_network_device").into_owned())?;
        if !on {
            return self.disconnect(&device).await;
        }
        let matches = |s: &Settings| bdaddr_of(s).as_deref() == Some(&bytes[..]);
        let profile = self
            .find_or_add("bluetooth", matches, || tether_profile(&bytes, name))
            .await?;
        self.activate(&profile, &device).await
    }

    /// NetworkManager's device for the paired Bluetooth device with this address.
    async fn bluetooth_device(&self, address: &str) -> Result<Option<String>, String> {
        let manager = self.proxy(ROOT, MANAGER).await?;
        let devices: Vec<OwnedObjectPath> = manager
            .call("GetDevices", &())
            .await
            .map_err(|e| describe(&e))?;
        for path in devices.iter().take(MOST) {
            let kind = self.get(path.as_str(), DEVICE, "DeviceType").await;
            if !kind.is_ok_and(|k| k.downcast_ref::<u32>().is_ok_and(|k| k == TYPE_BLUETOOTH)) {
                continue;
            }
            let found = self.get(path.as_str(), BLUETOOTH, "HwAddress").await;
            let same = found.is_ok_and(|a| {
                a.downcast_ref::<&str>()
                    .is_ok_and(|a| a.eq_ignore_ascii_case(address))
            });
            if same {
                return Ok(Some(path.to_string()));
            }
        }
        Ok(None)
    }
}

/// `AA:BB:CC:DD:EE:FF` as six bytes; anything else is not an address.
pub(crate) fn parse_address(text: &str) -> Option<[u8; 6]> {
    let mut bytes = [0u8; 6];
    let mut parts = text.split(':');
    for byte in &mut bytes {
        let part = parts.next()?;
        if part.len() != 2 || !part.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        *byte = u8::from_str_radix(part, 16).ok()?;
    }
    parts.next().is_none().then_some(bytes)
}

/// The address of the device a profile is for, from its `bluetooth` section.
fn bdaddr_of(settings: &Settings) -> Option<Vec<u8>> {
    let value = settings.get("bluetooth")?.get("bdaddr")?;
    let list = value.downcast_ref::<zbus::Array>().ok()?;
    Some(
        list.iter()
            .filter_map(|b| b.downcast_ref::<u8>().ok())
            .collect(),
    )
}

/// A connection to the network of the device, which only goes up when it is asked to and
/// takes addresses from the network.
pub(super) fn tether_profile(address: &[u8; 6], name: &str) -> NewProfile {
    let name: String = name
        .chars()
        .take(64)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect();
    NewProfile::from([
        (
            "connection",
            Section::from([
                ("id", text(&format!("{name} (Bluetooth network)"))),
                ("type", text("bluetooth")),
                ("autoconnect", Variant::from(false)),
            ]),
        ),
        (
            "bluetooth",
            Section::from([
                ("bdaddr", Variant::from(address.to_vec())),
                ("type", text("panu")),
            ]),
        ),
        ("ipv4", Section::from([("method", text("auto"))])),
        ("ipv6", Section::from([("method", text("auto"))])),
    ])
}
