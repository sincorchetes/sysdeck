//! The contract suite of `sysdeck-libvirt` for the reads, against our client and a fake daemon on
//! a private socket. The cases about actions join it in step 9c-2.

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

    fn change_world(&self, world: World) {
        if let Some(fake) = &self.fake {
            *fake.shared.world.lock().unwrap() = world;
        }
    }
}

sysdeck_libvirt::hypervisor_contract!(
    @cases RpcHarness,
    list_gives_every_domain,
    list_is_sorted_by_uuid_and_stable,
    list_of_none_is_empty,
    list_sanitizes_hostile_names,
    list_accepts_exactly_the_bound,
    list_refuses_more_than_the_bound,
    list_refuses_a_bad_reply,
    list_reports_the_connection,
    absent_service_is_unavailable,
    xml_has_an_inactive_and_a_live_text,
    xml_of_an_unknown_domain_is_not_found,
    xml_of_an_undefined_domain_is_not_found,
    xml_hash_follows_an_edit,
    xml_refuses_the_oversized_and_the_malformed,
    stats_are_per_domain,
    stats_are_only_for_active_domains,
    stats_refuse_a_bad_reply,
    reads_make_exactly_the_calls_asked,
    domain_gives_one_machine,
    domain_refuses_a_bad_reply
);
