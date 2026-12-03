//! `systemd-resolved` on a private bus, for the tests: a machine with a stub, servers on two
//! interfaces, a cache with some numbers, and a log of what was asked of it.

use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::{Connection, fdo, interface, message::Flags, message::Header};

/// What was asked, as `Method` or `Method interactive`.
pub type Calls = Arc<Mutex<Vec<String>>>;

/// An address as the bus gives it: interface, family and bytes.
type Wire = (i32, i32, Vec<u8>);

#[derive(Clone, Default)]
pub struct Machine {
    /// The names it cannot find.
    pub nothing_found: bool,
    /// `FlushCaches` is refused, as polkit would.
    pub refuses: bool,
}

struct Resolved {
    machine: Machine,
    calls: Calls,
}

impl Resolved {
    fn note(&self, method: &str, header: &Header<'_>) {
        let interactive = header
            .primary()
            .flags()
            .contains(Flags::ALLOW_INTERACTIVE_AUTH);
        let text = if interactive {
            format!("{method} interactive")
        } else {
            method.to_owned()
        };
        self.calls.lock().unwrap().push(text);
    }
}

#[interface(name = "org.freedesktop.resolve1.Manager")]
impl Resolved {
    #[zbus(property)]
    fn resolv_conf_mode(&self) -> String {
        "stub".into()
    }

    #[zbus(property, name = "DNSStubListener")]
    fn dns_stub_listener(&self) -> String {
        "yes".into()
    }

    #[zbus(property, name = "DNSSEC")]
    fn dnssec(&self) -> String {
        "allow-downgrade".into()
    }

    #[zbus(property, name = "DNSOverTLS")]
    fn dns_over_tls(&self) -> String {
        "no".into()
    }

    #[zbus(property, name = "LLMNR")]
    fn llmnr(&self) -> String {
        "yes".into()
    }

    #[zbus(property, name = "MulticastDNS")]
    fn multicast_dns(&self) -> String {
        "resolve".into()
    }

    #[zbus(property, name = "DNS")]
    fn dns(&self) -> Vec<Wire> {
        vec![
            (0, 2, vec![9, 9, 9, 9]),
            (3, 2, vec![192, 168, 1, 1]),
            (
                3,
                10,
                vec![0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
            ),
            // Not an address of any family: dropped.
            (3, 2, vec![1, 2, 3]),
        ]
    }

    #[zbus(property, name = "FallbackDNS")]
    fn fallback_dns(&self) -> Vec<Wire> {
        vec![(0, 2, vec![1, 1, 1, 1])]
    }

    #[zbus(property, name = "CurrentDNSServer")]
    fn current_dns_server(&self) -> Wire {
        (3, 2, vec![192, 168, 1, 1])
    }

    #[zbus(property)]
    fn domains(&self) -> Vec<(i32, String, bool)> {
        vec![(3, "lan".into(), false), (3, "~.".into(), true)]
    }

    #[zbus(property)]
    fn cache_statistics(&self) -> (u64, u64, u64) {
        (120, 900, 100)
    }

    #[zbus(property)]
    fn transaction_statistics(&self) -> (u64, u64) {
        (2, 4321)
    }

    #[zbus(property, name = "DNSSECStatistics")]
    fn dnssec_statistics(&self) -> (u64, u64, u64, u64) {
        (10, 20, 0, 1)
    }

    fn resolve_hostname(
        &self,
        _ifindex: i32,
        name: String,
        _family: i32,
        _flags: u64,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<(Vec<Wire>, String, u64)> {
        self.note("ResolveHostname", &header);
        if self.machine.nothing_found {
            return Err(fdo::Error::Failed(format!("'{name}' not found")));
        }
        // From the cache (1<<20), signed (1<<9) and encrypted (1<<18).
        let flags = (1_u64 << 20) | (1 << 9) | (1 << 18);
        Ok((
            vec![
                (3, 2, vec![93, 0, 0, 1]),
                (
                    3,
                    10,
                    vec![0x20, 1, 0xd, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
                ),
            ],
            "canonical.example".into(),
            flags,
        ))
    }

    fn resolve_address(
        &self,
        _ifindex: i32,
        _family: i32,
        _address: Vec<u8>,
        _flags: u64,
        #[zbus(header)] header: Header<'_>,
    ) -> (Vec<(i32, String)>, u64) {
        self.note("ResolveAddress", &header);
        (vec![(3, "one.one.one.one".into())], 1_u64 << 23)
    }

    fn flush_caches(&self, #[zbus(header)] header: Header<'_>) -> fdo::Result<()> {
        self.note("FlushCaches", &header);
        if self.machine.refuses {
            return Err(fdo::Error::AccessDenied(
                "Interactive authentication required.".into(),
            ));
        }
        Ok(())
    }

    fn reset_statistics(&self, #[zbus(header)] header: Header<'_>) {
        self.note("ResetStatistics", &header);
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
            .name("org.freedesktop.resolve1")
            .serve_at(
                "/org/freedesktop/resolve1",
                Resolved {
                    machine,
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
