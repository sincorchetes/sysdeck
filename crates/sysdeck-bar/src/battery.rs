//! The battery as UPower has it, read on a thread of its own so the bar never waits for it.
//! It is read again when UPower says that what the bar shows changed, not every few seconds.

use std::thread;
use std::time::Duration;

use futures_lite::StreamExt;
use futures_lite::future::block_on;
use sysdeck_serving::{changed, patience};
use sysdeck_wayland::reexports::calloop::channel::Sender;
use zbus::proxy::{CacheProperties, SignalStream};
use zbus::{Connection, Proxy};

const UPOWER: &str = "org.freedesktop.UPower";
const DEVICE: &str = "org.freedesktop.UPower.Device";
const BATTERY: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
/// What the bar shows is read from these; the energy, the rate and the time left that UPower
/// tells of every few seconds are no reason to wake up.
const SHOWN: [&str; 3] = ["IsPresent", "Percentage", "State"];
/// Read again even if UPower said nothing: it started after the bar, or it is not there.
const ANYWAY: Duration = Duration::from_secs(300);
/// `State` of a device: charging, and full while still plugged in.
const CHARGING: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Charge {
    pub percent: u8,
    pub charging: bool,
}

/// Sends what the battery says, now and whenever it changed, until nobody listens.
pub fn follow(tell: Sender<Option<Charge>>) {
    thread::spawn(move || {
        block_on(async {
            let bus = match Connection::system().await {
                Ok(bus) => bus,
                Err(error) => return eprintln!("sysdeck-bar: no battery shown: {error}"),
            };
            let mut changes = changes(&bus).await.ok();
            let mut told = None;
            loop {
                // Without UPower there is nothing to show, not a reason to stop looking.
                let now = read(&bus).await.ok().flatten();
                if news(&mut told, now) && tell.send(now).is_err() {
                    return;
                }
                next_change(&mut changes, ANYWAY).await;
            }
        });
    });
}

/// What UPower says changed in the battery.
async fn changes(bus: &Connection) -> zbus::Result<SignalStream<'static>> {
    let properties: Proxy<'static> = zbus::proxy::Builder::new(bus)
        .destination(UPOWER)
        .path(BATTERY)
        .interface("org.freedesktop.DBus.Properties")
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    properties.receive_signal("PropertiesChanged").await
}

/// Waits until something shown may have changed, or `longest`. Once the bus has closed the
/// stream, or there was none, it is always `longest`.
async fn next_change(changes: &mut Option<SignalStream<'static>>, longest: Duration) {
    let Some(stream) = changes else {
        return thread::sleep(longest);
    };
    let shown = async {
        while let Some(signal) = stream.next().await {
            if changed::touches(&signal, &SHOWN) {
                return true;
            }
        }
        false
    };
    if patience::within(longest, shown).await == Some(false) {
        *changes = None;
    }
}

/// Whether this reading is to be told: the first one, and then only what changed.
fn news(told: &mut Option<Option<Charge>>, now: Option<Charge>) -> bool {
    told.replace(now) != Some(now)
}

/// `None` on a machine with no battery.
async fn read(bus: &Connection) -> zbus::Result<Option<Charge>> {
    let device: Proxy<'_> = zbus::proxy::Builder::new(bus)
        .destination(UPOWER)
        .path(BATTERY)
        .interface(DEVICE)
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    if !device.get_property::<bool>("IsPresent").await? {
        return Ok(None);
    }
    let percent: f64 = device.get_property("Percentage").await?;
    let state: u32 = device.get_property("State").await?;
    Ok(Some(Charge {
        // Bounded first, so the conversion cannot lose anything that matters.
        percent: percent.clamp(0.0, 100.0).round() as u8,
        charging: state == CHARGING,
    }))
}

#[cfg(test)]
mod waiting;

#[cfg(test)]
mod tests {
    use sysdeck_testutil::PrivateBus;
    use zbus::interface;

    use super::*;

    struct Device {
        present: bool,
        percentage: f64,
        state: u32,
    }

    #[interface(name = "org.freedesktop.UPower.Device")]
    impl Device {
        #[zbus(property)]
        fn is_present(&self) -> bool {
            self.present
        }

        #[zbus(property)]
        fn percentage(&self) -> f64 {
            self.percentage
        }

        #[zbus(property)]
        fn state(&self) -> u32 {
            self.state
        }
    }

    async fn reading(device: Device) -> Option<Charge> {
        let bus = PrivateBus::start();
        let server = bus.connect().await;
        server.object_server().at(BATTERY, device).await.unwrap();
        server.request_name(UPOWER).await.unwrap();
        read(&bus.connect().await).await.unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_charge_is_rounded_and_told_apart_from_charging() {
        let device = Device {
            present: true,
            percentage: 86.6,
            state: 2,
        };
        let expected = Charge {
            percent: 87,
            charging: false,
        };
        assert_eq!(reading(device).await, Some(expected));
        let device = Device {
            present: true,
            percentage: 250.0,
            state: CHARGING,
        };
        let expected = Charge {
            percent: 100,
            charging: true,
        };
        assert_eq!(reading(device).await, Some(expected));
    }

    #[test]
    fn only_what_changed_is_told() {
        let charge = |percent| {
            Some(Charge {
                percent,
                charging: false,
            })
        };
        let mut told = None;
        assert!(news(&mut told, None));
        assert!(!news(&mut told, None));
        assert!(news(&mut told, charge(50)));
        assert!(!news(&mut told, charge(50)));
        assert!(news(&mut told, charge(49)));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_machine_without_a_battery_shows_none() {
        let device = Device {
            present: false,
            percentage: 0.0,
            state: 0,
        };
        assert_eq!(reading(device).await, None);
    }
}
