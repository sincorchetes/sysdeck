//! Passthrough is typed in the schema and blocked in the validator: a profile with a host device
//! loads as a `Draft` and can never become an `Applicable`.

mod common;

use common::{GPU, LINUX, WINDOWS11, host, with};
use sysdeck_machine_spec::{HOST_DEVICES_ENABLED, Loaded, check, load, parse};

const USB: &str = "[[host_devices]]\nusb = \"046d:c52b\"";
const PCI: &str = "[[host_devices]]\npci = \"0000:03:00.0\"\nalso = [\"0000:03:00.1\"]";

#[test]
fn the_switch_is_off() {
    const { assert!(!HOST_DEVICES_ENABLED) };
}

#[test]
fn every_profile_with_a_host_device_is_a_draft_that_stays_one() {
    for text in [
        with(WINDOWS11, USB),
        with(WINDOWS11, PCI),
        with(LINUX, USB),
        GPU.to_owned(),
    ] {
        let Loaded::Draft(draft) = load(text.as_bytes(), &host()).unwrap() else {
            panic!("a profile with a host device became applicable");
        };
        assert!(!draft.profile().host_devices.is_empty());
        let back = draft.clone().try_apply().unwrap_err();
        assert_eq!(*back, draft, "a refused draft comes back unchanged");
        assert!((*back).try_apply().is_err());
    }
}

#[test]
fn a_profile_without_one_is_applicable_and_holds_none() {
    for text in [WINDOWS11, LINUX] {
        let Loaded::Applicable(applicable) = load(text.as_bytes(), &host()).unwrap() else {
            panic!("expected applicable");
        };
        assert!(applicable.profile().host_devices.is_empty());
    }
}

#[test]
fn an_empty_draft_applies_and_keeps_every_other_field() {
    let draft = check(parse(WINDOWS11.as_bytes()).unwrap(), &host()).unwrap();
    let before = draft.profile().clone();
    let applicable = draft.try_apply().unwrap();
    let after = applicable.profile();
    assert_eq!(after.name, before.name);
    assert_eq!(after.disks, before.disks);
    assert_eq!(after.networks, before.networks);
    assert_eq!(after.cpu, before.cpu);
    assert_eq!(after.memory, before.memory);
    assert_eq!(after.firmware, before.firmware);
    assert_eq!(after.uuid, before.uuid);
    assert_eq!(
        (after.autostart, after.usb_redirect),
        (before.autostart, before.usb_redirect)
    );
}

#[test]
fn a_commented_out_device_is_not_a_device() {
    let text = with(WINDOWS11, "# [[host_devices]]\n# pci = \"0000:03:00.0\"");
    assert!(matches!(
        load(text.as_bytes(), &host()),
        Ok(Loaded::Applicable(_))
    ));
}
