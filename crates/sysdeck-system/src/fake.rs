//! `systemd-hostnamed`, `systemd-timedated` and `systemd-localed` on a private bus, for the
//! tests: a machine with a name, a clock and a language, and a log of what was asked of them.

use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::{Connection, fdo, interface};

pub type Calls = Arc<Mutex<Vec<String>>>;

/// What the fake machine is like.
#[derive(Clone)]
pub struct Machine {
    /// The three say no to a change, as polkit or a read-only `/etc` would.
    pub refuses: bool,
    pub static_name: &'static str,
    pub can_ntp: bool,
}

impl Default for Machine {
    fn default() -> Self {
        Self {
            refuses: false,
            static_name: "tank",
            can_ntp: true,
        }
    }
}

struct Hostname {
    machine: Machine,
    calls: Calls,
}

impl Hostname {
    fn change(&self, what: String) -> fdo::Result<()> {
        self.calls.lock().unwrap().push(what);
        if self.machine.refuses {
            return Err(fdo::Error::AccessDenied("Read-only file system".into()));
        }
        Ok(())
    }
}

#[interface(name = "org.freedesktop.hostname1")]
impl Hostname {
    #[zbus(property)]
    fn hostname(&self) -> String {
        "tank-live".into()
    }

    #[zbus(property)]
    fn static_hostname(&self) -> String {
        self.machine.static_name.into()
    }

    #[zbus(property)]
    fn pretty_hostname(&self) -> String {
        "Tank \u{1f4bb}".into()
    }

    #[zbus(property)]
    fn chassis(&self) -> String {
        "desktop".into()
    }

    #[zbus(property)]
    fn operating_system_pretty_name(&self) -> String {
        "NixOS 26.05".into()
    }

    #[zbus(property)]
    fn kernel_release(&self) -> String {
        "6.18.63".into()
    }

    fn set_static_hostname(&self, name: String, interactive: bool) -> fdo::Result<()> {
        self.change(format!("SetStaticHostname {name} {interactive}"))
    }

    fn set_hostname(&self, name: String, interactive: bool) -> fdo::Result<()> {
        self.change(format!("SetHostname {name} {interactive}"))
    }

    fn set_pretty_hostname(&self, name: String, interactive: bool) -> fdo::Result<()> {
        self.change(format!("SetPrettyHostname {name} {interactive}"))
    }
}

struct Timedate {
    machine: Machine,
    calls: Calls,
}

#[interface(name = "org.freedesktop.timedate1")]
impl Timedate {
    #[zbus(property)]
    fn timezone(&self) -> String {
        "Europe/Madrid".into()
    }

    #[zbus(property, name = "TimeUSec")]
    fn time_usec(&self) -> u64 {
        1_780_000_000 * 1_000_000
    }

    #[zbus(property, name = "NTP")]
    fn ntp(&self) -> bool {
        true
    }

    #[zbus(property, name = "CanNTP")]
    fn can_ntp(&self) -> bool {
        self.machine.can_ntp
    }

    #[zbus(property, name = "NTPSynchronized")]
    fn ntp_synchronized(&self) -> bool {
        true
    }

    #[zbus(property, name = "LocalRTC")]
    fn local_rtc(&self) -> bool {
        false
    }

    fn list_timezones(&self) -> Vec<String> {
        [
            "Europe/Madrid",
            "Europe/Paris",
            "UTC",
            "America/Argentina/Buenos_Aires",
        ]
        .map(String::from)
        .to_vec()
    }

    fn set_timezone(&self, zone: String, interactive: bool) -> fdo::Result<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("SetTimezone {zone} {interactive}"));
        if self.machine.refuses {
            return Err(fdo::Error::AccessDenied("Read-only file system".into()));
        }
        Ok(())
    }

    #[zbus(name = "SetNTP")]
    fn set_ntp(&self, on: bool, interactive: bool) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("SetNTP {on} {interactive}"));
    }
}

struct LocaleService {
    calls: Calls,
}

#[interface(name = "org.freedesktop.locale1")]
impl LocaleService {
    #[zbus(property)]
    fn locale(&self) -> Vec<String> {
        vec![
            "LANG=en_US.UTF-8".into(),
            "LC_TIME=es_ES.UTF-8".into(),
            // Not a variable of the language: the panel drops it.
            "PATH=/evil".into(),
        ]
    }

    #[zbus(property, name = "VConsoleKeymap")]
    fn vconsole_keymap(&self) -> String {
        "us".into()
    }

    #[zbus(property, name = "X11Layout")]
    fn x11_layout(&self) -> String {
        "us,es".into()
    }

    fn set_locale(&self, entries: Vec<String>, interactive: bool) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("SetLocale {} {interactive}", entries.join(",")));
    }

    #[zbus(name = "SetVConsoleKeyboard")]
    fn set_vconsole_keyboard(
        &self,
        keymap: String,
        toggle: String,
        convert: bool,
        interactive: bool,
    ) {
        self.calls.lock().unwrap().push(format!(
            "SetVConsoleKeyboard {keymap} [{toggle}] {convert} {interactive}"
        ));
    }
}

pub struct Fake {
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    pub calls: Calls,
}

impl Fake {
    pub async fn start(machine: Machine) -> Self {
        let calls = Calls::default();
        let bus = PrivateBus::start();
        let server = bus
            .builder()
            .name("org.freedesktop.hostname1")
            .serve_at(
                "/org/freedesktop/hostname1",
                Hostname {
                    machine: machine.clone(),
                    calls: calls.clone(),
                },
            )
            .build()
            .await
            .unwrap();
        server
            .request_name("org.freedesktop.timedate1")
            .await
            .unwrap();
        server
            .request_name("org.freedesktop.locale1")
            .await
            .unwrap();
        let objects = server.object_server();
        objects
            .at(
                "/org/freedesktop/timedate1",
                Timedate {
                    machine,
                    calls: calls.clone(),
                },
            )
            .await
            .unwrap();
        objects
            .at(
                "/org/freedesktop/locale1",
                LocaleService {
                    calls: calls.clone(),
                },
            )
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
