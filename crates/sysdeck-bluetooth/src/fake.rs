//! A BlueZ that lives on a private bus, for the tests: an adapter, a device that is
//! paired and one that is not, and a log of what it was asked to do.

use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::{Connection, ObjectPath, interface, object_server::SignalEmitter};

pub const ADAPTER: &str = "/org/bluez/hci0";
pub const SPEAKER: &str = "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_01";
pub const NEW: &str = "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_02";

/// What the fake was asked to do, in order.
pub type Calls = Arc<Mutex<Vec<String>>>;

#[derive(zbus::DBusError, Debug)]
#[zbus(prefix = "org.bluez.Error")]
pub enum BluezError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Failed(String),
}

struct FakeAdapter {
    powered: bool,
    discovering: bool,
    calls: Calls,
}

#[interface(name = "org.bluez.Adapter1")]
impl FakeAdapter {
    #[zbus(property)]
    fn alias(&self) -> String {
        "laptop".into()
    }

    #[zbus(property)]
    fn address(&self) -> String {
        "00:11:22:33:44:55".into()
    }

    #[zbus(property)]
    fn powered(&self) -> bool {
        self.powered
    }

    #[zbus(property)]
    fn set_powered(&mut self, on: bool) {
        self.calls.lock().unwrap().push(format!("Powered {on}"));
        self.powered = on;
    }

    #[zbus(property)]
    fn discovering(&self) -> bool {
        self.discovering
    }

    async fn start_discovery(&mut self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        self.calls.lock().unwrap().push("StartDiscovery".into());
        self.discovering = true;
        let _ = self.discovering_changed(&emitter).await;
    }

    async fn stop_discovery(&mut self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        self.calls.lock().unwrap().push("StopDiscovery".into());
        self.discovering = false;
        let _ = self.discovering_changed(&emitter).await;
    }

    fn remove_device(&mut self, device: ObjectPath<'_>) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("RemoveDevice {device}"));
    }
}

struct FakeDevice {
    alias: &'static str,
    paired: bool,
    connected: bool,
    trusted: bool,
    /// What `Connect` answers with, when it is to fail.
    refuses: Option<&'static str>,
    calls: Calls,
}

#[interface(name = "org.bluez.Device1")]
impl FakeDevice {
    #[zbus(property)]
    fn alias(&self) -> String {
        self.alias.into()
    }

    #[zbus(property)]
    fn address(&self) -> String {
        "AA:BB:CC:DD:EE:01".into()
    }

    #[zbus(property)]
    fn paired(&self) -> bool {
        self.paired
    }

    #[zbus(property)]
    fn connected(&self) -> bool {
        self.connected
    }

    #[zbus(property)]
    fn trusted(&self) -> bool {
        self.trusted
    }

    #[zbus(property)]
    fn set_trusted(&mut self, on: bool) {
        self.calls.lock().unwrap().push(format!("Trusted {on}"));
        self.trusted = on;
    }

    async fn connect(
        &mut self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<(), BluezError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("Connect {}", self.alias));
        if let Some(reason) = self.refuses {
            return Err(BluezError::Failed(reason.into()));
        }
        self.connected = true;
        let _ = self.connected_changed(&emitter).await;
        Ok(())
    }

    async fn disconnect(&mut self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("Disconnect {}", self.alias));
        self.connected = false;
        let _ = self.connected_changed(&emitter).await;
    }
}

/// The fake on its own bus, until dropped.
pub struct Fake {
    pub bus: PrivateBus,
    pub calls: Calls,
    _server: Connection,
}

impl Fake {
    /// A powered adapter, a paired speaker that will not connect (`refuses`) or will, and
    /// a device that is not paired.
    pub async fn start(refuses: Option<&'static str>) -> Self {
        let bus = PrivateBus::start();
        let calls = Calls::default();
        let adapter = FakeAdapter {
            powered: true,
            discovering: false,
            calls: calls.clone(),
        };
        let device = |alias, paired| FakeDevice {
            alias,
            paired,
            connected: false,
            trusted: false,
            refuses,
            calls: calls.clone(),
        };
        let server = bus
            .builder()
            .name("org.bluez")
            .serve_at("/", zbus::fdo::ObjectManager)
            .serve_at(ADAPTER, adapter)
            .serve_at(SPEAKER, device("Speaker", true))
            .serve_at(NEW, device("Gadget", false))
            .build()
            .await
            .expect("serve the fake BlueZ");
        Self {
            bus,
            calls,
            _server: server,
        }
    }

    /// What it has been asked, so far.
    pub fn log(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}
