//! The harness of the contract suite for libvirt-dbus: a private bus, the fake `org.libvirt` on
//! it, and the real client in front.

#![allow(dead_code)]

pub mod service;

use service::{FakeConnect, Shared, serve_domains};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use sysdeck_libvirt::contract::Harness;
use sysdeck_libvirt::{Call, World};
use sysdeck_libvirt_dbus::DbusHypervisor;
use sysdeck_machine_spec::Connection as Which;
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, block_on};

pub struct DbusHarness {
    _bus: PrivateBus,
    server: Option<Connection>,
    pub shared: Arc<Shared>,
    served: Mutex<usize>,
    hv: DbusHypervisor,
}

impl DbusHarness {
    /// How many domains the client asked the service about so far.
    pub fn domains_read(&self) -> usize {
        self.shared.domains_read.load(Ordering::SeqCst)
    }

    /// The address of the private bus, for a client that connects by itself.
    pub fn address(&self) -> String {
        self._bus.address().to_owned()
    }

    pub fn raw_client(&self) -> &Connection {
        self.server.as_ref().expect("a service is running")
    }
}

fn client_on(bus: &PrivateBus) -> DbusHypervisor {
    DbusHypervisor::on(block_on(bus.connect()))
}

impl Harness for DbusHarness {
    type Hv = DbusHypervisor;
    const CARRIES_RAW_BYTES: bool = false;
    const CONNECTIONS: &'static [Which] = &[Which::Session];

    fn start(_connection: Which, world: World) -> Self {
        let bus = PrivateBus::start();
        let count = world.domains.len();
        let shared = Arc::new(Shared::default());
        *shared.world.lock().unwrap() = world;
        let server = block_on(async {
            let server = bus
                .builder()
                .name("org.libvirt")
                .serve_at("/org/libvirt/QEMU", FakeConnect(shared.clone()))
                .build()
                .await
                .expect("the fake service starts");
            serve_domains(server.object_server(), &shared, 0, count).await;
            server
        });
        let hv = client_on(&bus);
        Self {
            _bus: bus,
            server: Some(server),
            shared,
            served: Mutex::new(count),
            hv,
        }
    }

    fn absent(_connection: Which) -> Self {
        let bus = PrivateBus::start();
        let hv = client_on(&bus);
        Self {
            _bus: bus,
            server: None,
            shared: Arc::new(Shared::default()),
            served: Mutex::new(0),
            hv,
        }
    }

    fn hypervisor(&self) -> &DbusHypervisor {
        &self.hv
    }

    fn calls(&self) -> Vec<Call> {
        self.shared.calls.lock().unwrap().clone()
    }

    fn change_world(&self, world: World) {
        let count = world.domains.len();
        *self.shared.world.lock().unwrap() = world;
        let mut served = self.served.lock().unwrap();
        block_on(serve_domains(
            self.raw_client().object_server(),
            &self.shared,
            *served,
            count,
        ));
        *served = count;
    }
}
