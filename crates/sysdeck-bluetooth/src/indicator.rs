//! What the Bluetooth indicator of the bar shows and does, with the same reading of BlueZ as
//! the panel (`bluez`). Nothing here pairs: a device that is not paired is left to the window
//! of the panel, which has the agent that asks for the PIN (there is only one). Everything
//! blocks, each on a connection of its own, so it is only called from a thread that can wait.

use std::{
    future::Future,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
        mpsc as plain,
    },
    thread,
    time::Duration,
};

use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::Connection;

use crate::{
    bluez::{Bluez, Command},
    model::{Device, Snapshot},
};

/// The most devices the menu lists.
pub const MOST_DEVICES: usize = 12;
/// How long a search goes on when it is not stopped: BlueZ would go on until the program that
/// asked is gone, and the battery of a laptop should not pay for a forgotten one.
pub const SEARCH_SECONDS: u64 = 30;

/// What the user saw of a device, to be checked against what is there when they choose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    path: String,
    address: String,
    paired: bool,
    connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dev {
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    /// Battery charge in percent, for the devices that report it.
    pub battery: Option<u8>,
    pub pin: Pin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub powered: bool,
    pub searching: bool,
    /// Whether other devices can find this machine now.
    pub discoverable: bool,
    pub devices: Vec<Dev>,
}

/// What came of choosing a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chosen {
    Done,
    /// It is not paired: that is done in the window of the panel.
    NeedsPairing,
    /// The device is gone or is not what the user chose any more: nothing was done.
    Changed,
    Failed,
}

fn dev_of(device: &Device) -> Dev {
    Dev {
        name: device.alias.clone(),
        paired: device.paired,
        connected: device.connected,
        battery: device.battery,
        pin: Pin {
            path: device.path.clone(),
            address: device.address.clone(),
            paired: device.paired,
            connected: device.connected,
        },
    }
}

#[cfg(feature = "testing")]
impl Dev {
    /// A device as a test of a menu needs one.
    pub fn for_test(name: &str, paired: bool, connected: bool, battery: Option<u8>) -> Self {
        Self {
            name: name.to_owned(),
            paired,
            connected,
            battery,
            pin: Pin {
                path: format!("/org/bluez/hci0/{name}"),
                address: name.to_owned(),
                paired,
                connected,
            },
        }
    }
}

/// `None` when the machine has no adapter. The devices are the ones that are paired and the
/// ones in range, in the order the panel lists them.
fn view_of(snapshot: &Snapshot) -> Option<View> {
    let adapter = snapshot.adapter.as_ref()?;
    Some(View {
        powered: adapter.powered,
        searching: adapter.discovering,
        discoverable: adapter.discoverable,
        devices: snapshot
            .devices
            .iter()
            .filter(|device| device.paired || device.rssi.is_some())
            .take(MOST_DEVICES)
            .map(dev_of)
            .collect(),
    })
}

/// What to ask BlueZ so that the device `pin` stands for is turned round, or why not: it must
/// still be there, with the same address, and as paired and connected as the user saw it.
fn plan(snapshot: &Snapshot, pin: &Pin) -> Result<Command, Chosen> {
    let device = snapshot
        .devices
        .iter()
        .find(|device| device.path == pin.path)
        .filter(|device| device.address == pin.address)
        .filter(|device| device.paired == pin.paired && device.connected == pin.connected)
        .ok_or(Chosen::Changed)?;
    let device = device.path.clone();
    match (pin.paired, pin.connected) {
        (false, _) => Err(Chosen::NeedsPairing),
        (true, true) => Ok(Command::Disconnect { device }),
        (true, false) => Ok(Command::Connect { device }),
    }
}

fn block<T>(work: impl Future<Output = T>) -> Option<T> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    Some(runtime.block_on(work))
}

async fn bluez() -> Option<Bluez> {
    Connection::system().await.ok().map(Bluez::new)
}

async fn snapshot() -> Option<Snapshot> {
    bluez().await?.snapshot().await.ok()
}

/// The adapter and the devices now.
pub fn read() -> Option<View> {
    block(async { view_of(&snapshot().await?) }).flatten()
}

/// Sends `()` for each thing BlueZ announces, until the receiver is gone or the connection is
/// lost.
pub fn follow(events: &mpsc::Sender<()>) {
    block(async {
        let mut changes = bluez().await?.changes().await.ok()?;
        while !events.is_closed() && changes.next().await.is_some() {
            // A full queue already has a reading coming.
            let _ = events.try_send(());
        }
        Some(())
    });
}

/// Runs what `command` makes of the first adapter, which is told by its path.
async fn on_adapter(command: impl FnOnce(String) -> Command) -> bool {
    let (Some(bluez), Some(snapshot)) = (bluez().await, snapshot().await) else {
        return false;
    };
    let Some(adapter) = snapshot.adapter else {
        return false;
    };
    bluez.run(&command(adapter.path)).await.is_ok()
}

/// Turns the adapter on or off.
pub fn set_power(on: bool) -> bool {
    block(on_adapter(|adapter| Command::Power { adapter, on })).unwrap_or(false)
}

/// Lets other devices find this machine for two minutes, or stops it.
pub fn set_discoverable(on: bool) -> bool {
    block(on_adapter(|adapter| Command::Discoverable { adapter, on })).unwrap_or(false)
}

/// The search that is going on, which is stopped by telling it.
static SEARCH: Mutex<Option<(u64, plain::Sender<()>)>> = Mutex::new(None);
/// Numbers the searches, so that one that ends never clears the one that came after it.
static SEARCHES: AtomicU64 = AtomicU64::new(0);

/// Starts looking for devices, for [`SEARCH_SECONDS`] or until it is stopped; or stops it.
/// BlueZ looks only while the program that asked is connected, so the search lives on a
/// thread that keeps its connection. Says whether it did what was asked.
pub fn search(on: bool) -> bool {
    let mut running = SEARCH.lock().unwrap_or_else(PoisonError::into_inner);
    if !on {
        return running
            .take()
            .is_some_and(|(_, stop)| stop.send(()).is_ok());
    }
    if running.is_some() {
        return true;
    }
    let (stop, stopped) = plain::channel();
    let mine = SEARCHES.fetch_add(1, Ordering::SeqCst);
    *running = Some((mine, stop));
    thread::spawn(move || {
        block(async {
            let (Some(bluez), Some(snapshot)) = (bluez().await, snapshot().await) else {
                return;
            };
            let Some(adapter) = snapshot.adapter.map(|adapter| adapter.path) else {
                return;
            };
            let scan = |on| Command::Scan {
                adapter: adapter.clone(),
                on,
            };
            if bluez.run(&scan(true)).await.is_ok() {
                // Whether it ran out or was stopped, it ends the same way.
                let _ = stopped.recv_timeout(Duration::from_secs(SEARCH_SECONDS));
                let _ = bluez.run(&scan(false)).await;
            }
        });
        let mut running = SEARCH.lock().unwrap_or_else(PoisonError::into_inner);
        if running.as_ref().is_some_and(|(id, _)| *id == mine) {
            *running = None;
        }
    });
    true
}

/// Connects the device `pin` stands for, or disconnects it if it was connected, if it is
/// still what the user saw.
pub fn choose(pin: &Pin) -> Chosen {
    block(async {
        let (Some(bluez), Some(now)) = (bluez().await, snapshot().await) else {
            return Chosen::Failed;
        };
        match plan(&now, pin) {
            Ok(command) if bluez.run(&command).await.is_ok() => Chosen::Done,
            Ok(_) => Chosen::Failed,
            Err(why) => why,
        }
    })
    .unwrap_or(Chosen::Failed)
}

#[cfg(test)]
mod tests;
