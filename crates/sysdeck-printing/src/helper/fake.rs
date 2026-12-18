//! A fake `org.opensuse.CupsPkHelper.Mechanism` on a private bus that records what it was asked
//! and answers as it was told. Dev-only (`cfg(test)`).

use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::{Connection, DBusError, interface};

const SERVICE: &str = "org.opensuse.CupsPkHelper.Mechanism";

/// How the fake answers every call.
#[derive(Clone)]
pub enum Answer {
    /// The empty text: it went well.
    Done,
    /// A text of error, as cups-pk-helper gives when cupsd refuses.
    Text(&'static str),
    /// The D-Bus error of a polkit refusal.
    NotPrivileged,
    /// Any other D-Bus error.
    Broken,
}

pub type Calls = Arc<Mutex<Vec<String>>>;

#[derive(Debug, DBusError)]
#[zbus(prefix = "org.opensuse.CupsPkHelper.Mechanism")]
enum MechanismError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotPrivileged(String),
    Broken(String),
}

struct Mechanism {
    answer: Answer,
    calls: Calls,
}

impl Mechanism {
    fn record(&self, text: String) -> Result<String, MechanismError> {
        self.calls.lock().unwrap().push(text);
        match &self.answer {
            Answer::Done => Ok(String::new()),
            Answer::Text(text) => Ok((*text).to_owned()),
            Answer::NotPrivileged => Err(MechanismError::NotPrivileged("no".into())),
            Answer::Broken => Err(MechanismError::Broken("no".into())),
        }
    }
}

#[interface(name = "org.opensuse.CupsPkHelper.Mechanism")]
impl Mechanism {
    fn printer_add(
        &self,
        name: &str,
        uri: &str,
        ppd: &str,
        info: &str,
        location: &str,
    ) -> Result<String, MechanismError> {
        self.record(format!(
            "PrinterAdd {name} {uri} {ppd} {info:?} {location:?}"
        ))
    }

    fn printer_delete(&self, name: &str) -> Result<String, MechanismError> {
        self.record(format!("PrinterDelete {name}"))
    }

    fn printer_set_default(&self, name: &str) -> Result<String, MechanismError> {
        self.record(format!("PrinterSetDefault {name}"))
    }

    fn printer_set_enabled(&self, name: &str, enabled: bool) -> Result<String, MechanismError> {
        self.record(format!("PrinterSetEnabled {name} {enabled}"))
    }

    fn printer_set_accept_jobs(
        &self,
        name: &str,
        accepting: bool,
        reason: &str,
    ) -> Result<String, MechanismError> {
        self.record(format!(
            "PrinterSetAcceptJobs {name} {accepting} {reason:?}"
        ))
    }
}

/// Serves the fake as the helper; keep the connection while it is needed.
pub async fn serve(bus: &PrivateBus, answer: Answer) -> (Connection, Calls) {
    let calls = Calls::default();
    let mechanism = Mechanism {
        answer,
        calls: Arc::clone(&calls),
    };
    let conn = bus
        .builder()
        .name(SERVICE)
        .serve_at("/", mechanism)
        .build()
        .await
        .unwrap();
    (conn, calls)
}
