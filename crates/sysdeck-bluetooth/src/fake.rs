//! A BlueZ that lives on a private bus, for the tests: an adapter, a device that is
//! paired and one that is not, and a log of what it was asked to do.

use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::{Connection, ObjectPath, interface, message::Header, object_server::SignalEmitter};

mod network;
mod pairing;

pub use network::{BRIDGE_DEVICE, PHONE_ADDRESS, PHONE_DEVICE, serve_nm};
use network::{NetworkServer, PhoneNetwork};
use pairing::{Agents, FakeAgentManager};
pub use pairing::{Registered, Scenario};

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
    AlreadyExists(String),
    AuthenticationRejected(String),
    AuthenticationCanceled(String),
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
    /// Behind a lock because pairing, which takes a long time, must let a cancel through.
    paired: Mutex<bool>,
    connected: bool,
    trusted: bool,
    /// What `Connect` answers with, when it is to fail.
    refuses: Option<&'static str>,
    /// Where this device lives, and what pairing with it asks the agent.
    path: &'static str,
    scenario: Scenario,
    agents: Agents,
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
        *self.paired.lock().unwrap()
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

    /// Pairs the way BlueZ does: asking the agent that whoever called has registered.
    async fn pair(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<(), BluezError> {
        self.calls.lock().unwrap().push("Pair".into());
        let registered = self.agents.lock().unwrap().clone();
        let sender = header.sender().map(ToString::to_string);
        let Some(agent) = registered.filter(|a| Some(&a.sender) == sender.as_ref()) else {
            return Err(BluezError::Failed("No agent is registered".into()));
        };
        pairing::ask(connection, &agent, self.scenario, self.path, &self.calls).await?;
        *self.paired.lock().unwrap() = true;
        let _ = self.paired_changed(&emitter).await;
        Ok(())
    }

    fn cancel_pairing(&self) {
        self.calls.lock().unwrap().push("CancelPairing".into());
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
    agents: Agents,
    _server: Connection,
}

impl Fake {
    /// A powered adapter, a paired speaker that will not connect (`refuses`) or will, and
    /// a device that is not paired.
    pub async fn start(refuses: Option<&'static str>) -> Self {
        Self::pairing(refuses, Scenario::Confirm(123_456)).await
    }

    /// The same, with the device that is not paired asking `scenario` when paired with.
    pub async fn pairing(refuses: Option<&'static str>, scenario: Scenario) -> Self {
        Self::build(refuses, scenario, None).await
    }

    /// A BlueZ that refuses every agent, for what happens when it cannot be told about ours.
    pub async fn refusing_agents(reason: &'static str) -> Self {
        Self::build(None, Scenario::Confirm(1), Some(reason)).await
    }

    async fn build(
        refuses: Option<&'static str>,
        scenario: Scenario,
        refuses_agents: Option<&'static str>,
    ) -> Self {
        let bus = PrivateBus::start();
        let calls = Calls::default();
        let agents = Agents::default();
        let adapter = FakeAdapter {
            powered: true,
            discovering: false,
            calls: calls.clone(),
        };
        let device = |alias, paired, path| FakeDevice {
            alias,
            paired: Mutex::new(paired),
            connected: false,
            trusted: false,
            refuses,
            path,
            scenario,
            agents: agents.clone(),
            calls: calls.clone(),
        };
        let manager = FakeAgentManager {
            agents: agents.clone(),
            calls: calls.clone(),
            refuses: refuses_agents,
        };
        let server = bus
            .builder()
            .name("org.bluez")
            .serve_at("/", zbus::fdo::ObjectManager)
            .serve_at(ADAPTER, adapter)
            .serve_at(
                ADAPTER,
                NetworkServer {
                    calls: calls.clone(),
                },
            )
            .serve_at(SPEAKER, PhoneNetwork)
            .serve_at("/org/bluez", manager)
            .serve_at(SPEAKER, device("Speaker", true, SPEAKER))
            .serve_at(NEW, device("Gadget", false, NEW))
            .build()
            .await
            .expect("serve the fake BlueZ");
        Self {
            bus,
            calls,
            agents,
            _server: server,
        }
    }

    /// The agent that was registered, if one was.
    pub fn agent(&self) -> Option<Registered> {
        self.agents.lock().unwrap().clone()
    }

    /// What it has been asked, so far.
    pub fn log(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}
