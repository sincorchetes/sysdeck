//! The battery as UPower has it, read on a thread of its own so the bar never waits for it.

use std::thread;
use std::time::Duration;

use futures_lite::future::block_on;
use smithay_client_toolkit::reexports::calloop::channel::Sender;
use zbus::proxy::CacheProperties;
use zbus::{Connection, Proxy};

const UPOWER: &str = "org.freedesktop.UPower";
const DEVICE: &str = "org.freedesktop.UPower.Device";
const BATTERY: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
/// A cable plugged in shows within this.
const EVERY: Duration = Duration::from_secs(20);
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
            let mut told = None;
            loop {
                // Without UPower there is nothing to show, not a reason to stop looking.
                let now = read(&bus).await.ok().flatten();
                if news(&mut told, now) && tell.send(now).is_err() {
                    return;
                }
                thread::sleep(EVERY);
            }
        });
    });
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
