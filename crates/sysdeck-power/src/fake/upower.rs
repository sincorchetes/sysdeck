//! UPower on the private bus: the machine, its power source and its two devices.

use zbus::interface;

use super::Machine;

pub(super) struct FakeUPower {
    pub(super) machine: Machine,
}

#[interface(name = "org.freedesktop.UPower")]
impl FakeUPower {
    #[zbus(property)]
    fn on_battery(&self) -> bool {
        self.machine.on_battery
    }

    #[zbus(property)]
    fn lid_is_present(&self) -> bool {
        self.machine.laptop
    }

    fn enumerate_devices(&self) -> Vec<zbus::OwnedObjectPath> {
        let mut paths = vec!["/org/freedesktop/UPower/devices/line_power_AC".to_owned()];
        if self.machine.laptop {
            paths.push("/org/freedesktop/UPower/devices/battery_BAT0".into());
        }
        paths.push("/org/outside/the/tree".into());
        paths
            .into_iter()
            .map(|p| zbus::OwnedObjectPath::try_from(p).unwrap())
            .collect()
    }
}

pub(super) struct FakeDevice {
    pub(super) kind: u32,
}

#[interface(name = "org.freedesktop.UPower.Device")]
impl FakeDevice {
    #[zbus(property, name = "Type")]
    fn kind(&self) -> u32 {
        self.kind
    }

    #[zbus(property)]
    fn is_present(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        2
    }

    #[zbus(property)]
    fn percentage(&self) -> f64 {
        67.0
    }

    #[zbus(property)]
    fn time_to_empty(&self) -> i64 {
        7800
    }

    #[zbus(property)]
    fn time_to_full(&self) -> i64 {
        0
    }

    #[zbus(property)]
    fn energy_rate(&self) -> f64 {
        8.2
    }

    #[zbus(property)]
    fn capacity(&self) -> f64 {
        91.0
    }

    #[zbus(property)]
    fn model(&self) -> String {
        "BAT0".into()
    }
}
