//! The contract suite, against the in-memory fake.

use sysdeck_libvirt::{Call, FakeHypervisor, Unavailable, World, contract::Harness};
use sysdeck_machine_spec::Connection;

struct FakeHarness(FakeHypervisor);

impl Harness for FakeHarness {
    type Hv = FakeHypervisor;
    const CARRIES_RAW_BYTES: bool = true;
    const CONNECTIONS: &'static [Connection] = &[Connection::Session, Connection::System];
    const GUEST_FREEZE: bool = true;

    fn start(connection: Connection, world: World) -> Self {
        Self(FakeHypervisor::new(connection, world))
    }

    fn absent(connection: Connection) -> Self {
        Self(FakeHypervisor::absent(
            connection,
            Unavailable::NotInstalled,
        ))
    }

    fn hypervisor(&self) -> &FakeHypervisor {
        &self.0
    }

    fn calls(&self) -> Vec<Call> {
        self.0.calls()
    }

    fn frozen(&self) -> Vec<sysdeck_libvirt::DomainUuid> {
        self.0.frozen()
    }

    fn change_world(&self, world: World) {
        self.0.set_world(world);
    }
}

sysdeck_libvirt::hypervisor_contract!(FakeHarness);
