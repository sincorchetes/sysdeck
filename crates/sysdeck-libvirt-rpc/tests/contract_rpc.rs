//! The whole contract suite of `sysdeck-libvirt`, against our client and a fake daemon on
//! a private socket: the reads and the actions.

mod support;

use std::time::Duration;

use support::{fake::Fake, mine};
use sysdeck_libvirt::{Call, World, contract::Harness};
use sysdeck_libvirt_rpc::RpcHypervisor;
use sysdeck_machine_spec::Connection;
use sysdeck_testutil::TempDir;

/// The client is the first field: it closes its connection before the fake is stopped, which
/// waits for every connection to end.
pub struct RpcHarness {
    hv: RpcHypervisor,
    fake: Option<Fake>,
    _dir: Option<TempDir>,
}

impl Harness for RpcHarness {
    type Hv = RpcHypervisor;
    const CARRIES_RAW_BYTES: bool = true;
    const CONSOLE: bool = true;
    const GUEST_FREEZE: bool = true;
    const CONNECTIONS: &'static [Connection] = &[Connection::Session, Connection::System];

    fn start(connection: Connection, world: World) -> Self {
        let fake = Fake::start(world);
        let hv = RpcHypervisor::at(
            &fake.path,
            fake.owner(),
            connection,
            Duration::from_secs(10),
        );
        Self {
            fake: Some(fake),
            _dir: None,
            hv,
        }
    }

    fn absent(connection: Connection) -> Self {
        let dir = TempDir::new("rpc-absent");
        let socket = dir.path().join("none");
        let hv = RpcHypervisor::at(&socket, mine(&dir), connection, Duration::from_secs(10));
        Self {
            fake: None,
            _dir: Some(dir),
            hv,
        }
    }

    fn hypervisor(&self) -> &RpcHypervisor {
        &self.hv
    }

    fn calls(&self) -> Vec<Call> {
        self.fake.as_ref().map(Fake::calls).unwrap_or_default()
    }

    fn console_received(&self) -> Vec<u8> {
        self.fake
            .as_ref()
            .map(|fake| fake.shared.console_in.lock().unwrap().clone())
            .unwrap_or_default()
    }

    fn frozen(&self) -> Vec<sysdeck_libvirt::DomainUuid> {
        let Some(fake) = &self.fake else {
            return Vec::new();
        };
        let world = fake.shared.world.lock().unwrap();
        let mut frozen: Vec<_> = world
            .domains
            .iter()
            .filter(|d| d.frozen)
            .filter_map(|d| sysdeck_libvirt::DomainUuid::parse(&d.raw.uuid).ok())
            .collect();
        frozen.sort();
        frozen
    }

    fn change_world(&self, world: World) {
        if let Some(fake) = &self.fake {
            *fake.shared.world.lock().unwrap() = world;
        }
    }
}

sysdeck_libvirt::hypervisor_contract!(RpcHarness);
