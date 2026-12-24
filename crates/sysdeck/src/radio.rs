//! `sysdeck --radio wifi|bluetooth|airplane`: the keys of the radios. The state is read from
//! NetworkManager and BlueZ, what each radio must be afterwards is decided here (`plan`, pure),
//! and the two are told to switch, as the panels do, from the unprivileged session. A radio that
//! this machine does not have is left alone.

use std::time::Duration;

use futures_util::future::BoxFuture;

use crate::osd::Changed;

/// How long the whole key may take: a key that waits for a bus that does not answer is no key.
const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Radio {
    Wifi,
    Bluetooth,
    /// Every radio off, or, if none was on, every radio on.
    Airplane,
}

impl Radio {
    /// From the word a key bind passes.
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "wifi" => Some(Self::Wifi),
            "bluetooth" => Some(Self::Bluetooth),
            "airplane" => Some(Self::Airplane),
            _ => None,
        }
    }
}

/// Each radio, on or off; `None` where the machine has none (or its service does not answer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Radios {
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
}

impl Radios {
    fn any_on(self) -> bool {
        self.wifi == Some(true) || self.bluetooth == Some(true)
    }
}

/// What each radio must be after the key, from what they are now. `None`: not touched.
pub fn plan(radio: Radio, now: Radios) -> Radios {
    let opposite = |state: Option<bool>| state.map(|on| !on);
    match radio {
        Radio::Wifi => Radios {
            wifi: opposite(now.wifi),
            bluetooth: None,
        },
        Radio::Bluetooth => Radios {
            wifi: None,
            bluetooth: opposite(now.bluetooth),
        },
        Radio::Airplane => {
            // With any radio on they all go off; with none on they all come back.
            let on = !now.any_on();
            Radios {
                wifi: now.wifi.map(|_| on),
                bluetooth: now.bluetooth.map(|_| on),
            }
        }
    }
}

/// What is shown once the radios are as they are: the one that was pressed, or the airplane
/// mode, which is on when no radio is. `None` if there was no radio to show.
pub fn told(radio: Radio, left: Radios) -> Option<Changed> {
    match radio {
        Radio::Wifi => left.wifi.map(Changed::Wifi),
        Radio::Bluetooth => left.bluetooth.map(Changed::Bluetooth),
        Radio::Airplane => (left.wifi.is_some() || left.bluetooth.is_some())
            .then(|| Changed::Airplane(!left.any_on())),
    }
}

/// What a radio that could not be asked is worth: nothing, and a line in the journal.
fn report<T>(what: &str, result: Result<T, String>) -> Option<T> {
    result
        .inspect_err(|why| eprintln!("sysdeck: {what}: {why}"))
        .ok()
}

#[cfg(feature = "wifi")]
async fn wifi_now() -> Option<bool> {
    report("Wi-Fi", sysdeck_wifi::keys::enabled().await)
}

#[cfg(feature = "wifi")]
async fn wifi_set(on: bool) -> Option<bool> {
    match report("Wi-Fi", sysdeck_wifi::keys::set(on).await) {
        Some(state) => Some(state),
        None => wifi_now().await,
    }
}

#[cfg(not(feature = "wifi"))]
async fn wifi_now() -> Option<bool> {
    None
}

#[cfg(not(feature = "wifi"))]
async fn wifi_set(_: bool) -> Option<bool> {
    None
}

#[cfg(feature = "bluetooth")]
async fn bluetooth_now() -> Option<bool> {
    report("Bluetooth", sysdeck_bluetooth::keys::enabled().await).flatten()
}

#[cfg(feature = "bluetooth")]
async fn bluetooth_set(on: bool) -> Option<bool> {
    // A radio that refused is not "no radio": what it is now is what the notice must say.
    match report("Bluetooth", sysdeck_bluetooth::keys::set(on).await) {
        Some(state) => state,
        None => bluetooth_now().await,
    }
}

#[cfg(not(feature = "bluetooth"))]
async fn bluetooth_now() -> Option<bool> {
    None
}

#[cfg(not(feature = "bluetooth"))]
async fn bluetooth_set(_: bool) -> Option<bool> {
    None
}

/// Where the radios are read and switched: the system's, or a fake in the tests.
trait Backend: Sync {
    fn read(&self) -> BoxFuture<'_, Radios>;
    /// Switches what `want` says (`None`: not touched) and gives what each radio is afterwards;
    /// the ones not touched are as `now` says.
    fn set(&self, want: Radios, now: Radios) -> BoxFuture<'_, Radios>;
}

/// NetworkManager and BlueZ, over the system bus.
struct System;

impl Backend for System {
    fn read(&self) -> BoxFuture<'_, Radios> {
        Box::pin(async {
            Radios {
                wifi: wifi_now().await,
                bluetooth: bluetooth_now().await,
            }
        })
    }

    fn set(&self, want: Radios, now: Radios) -> BoxFuture<'_, Radios> {
        Box::pin(async move {
            Radios {
                wifi: match want.wifi {
                    Some(on) => wifi_set(on).await,
                    None => now.wifi,
                },
                bluetooth: match want.bluetooth {
                    Some(on) => bluetooth_set(on).await,
                    None => now.bluetooth,
                },
            }
        })
    }
}

/// Reads the radios, switches what the plan says and says what is left.
async fn press_on(backend: &dyn Backend, radio: Radio) -> Option<Changed> {
    let now = backend.read().await;
    let want = plan(radio, now);
    told(radio, backend.set(want, now).await)
}

/// One press. `None` if the machine has no radio the key is about.
pub async fn press(radio: Radio) -> Result<Option<Changed>, String> {
    tokio::time::timeout(PATIENCE, press_on(&System, radio))
        .await
        .map_err(|_| "the radios did not answer in time".to_owned())
}

#[cfg(test)]
mod tests;
