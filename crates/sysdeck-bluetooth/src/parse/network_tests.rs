//! Reading the network a device offers.

use super::tests::{add, device_props, one_adapter, props, value};
use super::*;

#[test]
fn a_device_that_offers_its_network_says_whether_it_is_in_use() {
    let mut objects = one_adapter();
    let mut offers = |path: &str, connected: bool| {
        let network = props(vec![("Connected", value(connected))]);
        add(
            &mut objects,
            path,
            vec![
                (DEVICE, device_props("Phone", true, false)),
                (NETWORK, network),
            ],
        );
    };
    offers("/org/bluez/hci0/dev_AA", false);
    offers("/org/bluez/hci0/dev_BB", true);
    add(
        &mut objects,
        "/org/bluez/hci0/dev_CC",
        vec![(DEVICE, device_props("Plain", true, false))],
    );
    let found = snapshot(&objects);
    let network = |suffix: &str| {
        found
            .devices
            .iter()
            .find(|d| d.path.ends_with(suffix))
            .unwrap()
            .network
    };
    assert_eq!(network("dev_AA"), Some(false));
    assert_eq!(network("dev_BB"), Some(true));
    assert_eq!(network("dev_CC"), None);
}
