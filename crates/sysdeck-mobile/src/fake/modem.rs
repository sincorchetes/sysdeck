//! What the fake ModemManager says of a modem and of its SIM.

use zbus::interface;

use super::Calls;

pub struct Modem {
    pub model: &'static str,
    /// ModemManager's `UnlockRequired`: 1 when ready, 2 when it wants its PIN.
    pub lock: u32,
    pub sim: &'static str,
}

#[interface(name = "org.freedesktop.ModemManager1.Modem")]
impl Modem {
    #[zbus(property)]
    fn manufacturer(&self) -> String {
        "Quectel".into()
    }

    #[zbus(property)]
    fn model(&self) -> String {
        self.model.into()
    }

    #[zbus(property)]
    fn signal_quality(&self) -> (u32, bool) {
        (77, true)
    }

    #[zbus(property)]
    fn access_technologies(&self) -> u32 {
        1 << 14
    }

    #[zbus(property)]
    fn unlock_required(&self) -> u32 {
        self.lock
    }

    #[zbus(property)]
    fn sim(&self) -> zbus::OwnedObjectPath {
        zbus::OwnedObjectPath::try_from(self.sim).expect("a valid path")
    }
}

pub struct ThreeGpp;

#[interface(name = "org.freedesktop.ModemManager1.Modem.Modem3gpp")]
impl ThreeGpp {
    #[zbus(property)]
    fn operator_name(&self) -> String {
        "Orange".into()
    }
}

/// A SIM that takes a PIN. The log says how long the PIN was, never what it was.
pub struct Sim {
    pub calls: Calls,
}

#[interface(name = "org.freedesktop.ModemManager1.Sim")]
impl Sim {
    fn send_pin(&self, pin: String) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("SendPin length={}", pin.len()));
    }
}
