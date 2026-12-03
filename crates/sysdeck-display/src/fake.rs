//! `systemd-logind` on a private bus, for the tests: the session of the caller, which writes down
//! the brightness it is asked to set and whether polkit was allowed to ask.

use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::{Connection, fdo, interface, message::Flags, message::Header};

/// What was asked, as `subsystem name value interactive`.
pub type Calls = Arc<Mutex<Vec<String>>>;

struct Session {
    refuses: bool,
    calls: Calls,
}

#[interface(name = "org.freedesktop.login1.Session")]
impl Session {
    fn set_brightness(
        &self,
        subsystem: String,
        name: String,
        value: u32,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        let interactive = header
            .primary()
            .flags()
            .contains(Flags::ALLOW_INTERACTIVE_AUTH);
        self.calls
            .lock()
            .unwrap()
            .push(format!("{subsystem} {name} {value} {interactive}"));
        if self.refuses {
            return Err(fdo::Error::AccessDenied("Session is not active".into()));
        }
        Ok(())
    }
}

pub struct Fake {
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    pub calls: Calls,
}

impl Fake {
    pub async fn start(refuses: bool) -> Self {
        let calls = Calls::default();
        let bus = PrivateBus::start();
        let server = bus
            .builder()
            .name("org.freedesktop.login1")
            .serve_at(
                "/org/freedesktop/login1/session/auto",
                Session {
                    refuses,
                    calls: calls.clone(),
                },
            )
            .build()
            .await
            .unwrap();
        let client = bus.connect().await;
        Self {
            _bus: bus,
            _server: server,
            client,
            calls,
        }
    }

    pub async fn client(&self) -> Connection {
        self.client.clone()
    }
}
