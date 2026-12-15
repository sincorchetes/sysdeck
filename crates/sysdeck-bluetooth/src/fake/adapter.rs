//! The adapter of the fake BlueZ: its properties, and the calls it logs.

use zbus::{ObjectPath, interface, object_server::SignalEmitter};

use super::Calls;

pub(super) struct FakeAdapter {
    pub(super) powered: bool,
    pub(super) discovering: bool,
    pub(super) discoverable: bool,
    pub(super) calls: Calls,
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

    #[zbus(property)]
    fn discoverable(&self) -> bool {
        self.discoverable
    }

    #[zbus(property)]
    fn set_discoverable(&mut self, on: bool) {
        self.note(format!("Discoverable {on}"));
        self.discoverable = on;
    }

    #[zbus(property)]
    fn discoverable_timeout(&self) -> u32 {
        0
    }

    #[zbus(property)]
    fn set_discoverable_timeout(&mut self, seconds: u32) {
        self.note(format!("DiscoverableTimeout {seconds}"));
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
        self.note(format!("RemoveDevice {device}"));
    }
}

impl FakeAdapter {
    fn note(&self, line: String) {
        self.calls.lock().unwrap().push(line);
    }
}
