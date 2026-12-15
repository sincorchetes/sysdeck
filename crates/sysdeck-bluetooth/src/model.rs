//! What the panel knows about Bluetooth: the adapter and the devices around it.

/// Most devices kept. A busy place can fill the list while scanning, and each one costs
/// memory and a line on screen, so the rest are dropped.
pub const MAX_DEVICES: usize = 256;
/// Longest name kept, in characters. Names come from the devices themselves.
pub const MAX_NAME: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    /// Its object path in BlueZ, which is how it is told what to do.
    pub path: String,
    pub alias: String,
    pub address: String,
    pub powered: bool,
    pub discovering: bool,
    /// Whether this machine is sharing its connection with devices that ask for it.
    pub sharing: bool,
    /// Whether other devices can find this machine now.
    pub discoverable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub path: String,
    pub address: String,
    pub alias: String,
    pub paired: bool,
    pub connected: bool,
    pub trusted: bool,
    /// Signal strength in dBm, only while the device is in range.
    pub rssi: Option<i16>,
    /// Battery charge in percent, for the devices that report it.
    pub battery: Option<u8>,
    /// `Some(in use)` when the device offers its network (a phone with tethering on).
    pub network: Option<bool>,
}

/// Everything about Bluetooth at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    /// The first adapter, if there is one. A machine with several is shown by its first.
    pub adapter: Option<Adapter>,
    /// The devices of that adapter, connected ones first.
    pub devices: Vec<Device>,
}

impl Device {
    /// The order of the list: connected, then paired, then the rest, by name.
    fn order(&self) -> (bool, bool, String, &str) {
        (
            !self.connected,
            !self.paired,
            self.alias.to_lowercase(),
            &self.address,
        )
    }
}

/// Sorts the devices into the order they are listed in.
pub fn sort(devices: &mut [Device]) {
    devices.sort_by(|a, b| a.order().cmp(&b.order()));
}

/// A name that is safe to show: devices choose their own names, so control characters
/// (which could move the cursor or start an escape sequence) are replaced and the length
/// is bounded.
pub fn clean_name(raw: &str) -> String {
    raw.chars()
        .take(MAX_NAME)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// What the user knows a device as: its name when it is on the list, and otherwise the
/// address that BlueZ spells in its object path (`dev_AA_BB_...`).
pub fn device_name(path: &str, devices: &[Device]) -> String {
    if let Some(device) = devices.iter().find(|d| d.path == path) {
        return device.alias.clone();
    }
    let tail = path.rsplit('/').next().unwrap_or(path);
    match tail.strip_prefix("dev_") {
        Some(address) => clean_name(&address.replace('_', ":")),
        None => clean_name(tail),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(alias: &str, address: &str, paired: bool, connected: bool) -> Device {
        Device {
            path: format!("/dev/{address}"),
            address: address.into(),
            alias: alias.into(),
            paired,
            connected,
            trusted: false,
            rssi: None,
            battery: None,
            network: None,
        }
    }

    fn names(devices: &[Device]) -> Vec<&str> {
        devices.iter().map(|d| d.alias.as_str()).collect()
    }

    #[test]
    fn connected_devices_come_first_then_paired_then_the_rest() {
        let mut devices = vec![
            device("Other", "03", false, false),
            device("Paired", "02", true, false),
            device("Connected", "01", true, true),
        ];
        sort(&mut devices);
        assert_eq!(names(&devices), ["Connected", "Paired", "Other"]);
    }

    #[test]
    fn within_a_group_the_names_are_sorted_ignoring_case_and_then_by_address() {
        let mut devices = vec![
            device("beta", "02", true, false),
            device("Alpha", "09", true, false),
            device("alpha", "01", true, false),
        ];
        sort(&mut devices);
        let addresses: Vec<_> = devices.iter().map(|d| d.address.as_str()).collect();
        assert_eq!(addresses, ["01", "09", "02"]);
    }

    #[test]
    fn a_connected_device_that_is_not_paired_still_comes_before_a_paired_one() {
        let mut devices = vec![
            device("Paired", "02", true, false),
            device("Connected", "01", false, true),
        ];
        sort(&mut devices);
        assert_eq!(names(&devices), ["Connected", "Paired"]);
    }

    #[test]
    fn control_characters_in_a_name_are_replaced() {
        assert_eq!(clean_name("a\x1b[31mb\nc\u{7}"), "a?[31mb?c?");
        assert_eq!(clean_name("Sony \u{e9}\u{4e16}"), "Sony \u{e9}\u{4e16}");
    }

    #[test]
    fn a_device_on_the_list_is_named_by_its_alias() {
        let devices = vec![device("Speaker", "AA", true, false)];
        assert_eq!(device_name("/dev/AA", &devices), "Speaker");
    }

    #[test]
    fn one_that_is_not_on_the_list_is_named_by_the_address_in_its_path() {
        let path = "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_01";
        assert_eq!(device_name(path, &[]), "AA:BB:CC:DD:EE:01");
    }

    #[test]
    fn a_path_that_is_not_a_device_is_named_by_its_last_part_and_cleaned() {
        assert_eq!(device_name("/org/bluez/hci0", &[]), "hci0");
        assert_eq!(device_name("/x/dev_A\u{1b}B", &[]), "A?B");
        assert_eq!(device_name("", &[]), "");
    }

    #[test]
    fn a_name_is_cut_at_the_limit_in_characters() {
        let long = "\u{e9}".repeat(MAX_NAME + 10);
        assert_eq!(clean_name(&long).chars().count(), MAX_NAME);
        let exact = "x".repeat(MAX_NAME);
        assert_eq!(clean_name(&exact), exact);
    }
}
