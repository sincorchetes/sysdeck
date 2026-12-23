//! The contract suite: one set of behaviors that **every** `Hypervisor` implementation must
//! show, run against the in-memory fake, against `sysdeck-libvirt-dbus` (a fake `org.libvirt` on
//! a private bus) and against `sysdeck-libvirt-rpc` (a fake RPC server on a private socket)
//! (`docs/design/machines.md`, "The doubled transport risk"). A behavior is part of the contract
//! or it is not allowed to differ.
//!
//! An implementation provides a [`Harness`]: a backend that serves a [`World`] and records what
//! it was asked. Then `hypervisor_contract!(MyHarness);` makes one test for each case. The cases
//! cover the rejection paths as much as the happy path.

mod act;
mod console;
mod guest;
mod list;
mod stats;
mod xml;

use crate::error::HvError;
use crate::hypervisor::{Call, Hypervisor};
use crate::world::World;
use sysdeck_machine_spec::Connection;

/// A backend the suite can start, change and question.
pub trait Harness: Sized {
    type Hv: Hypervisor;

    /// Can the transport carry a NUL or invalid UTF-8 inside a text? The RPC one can; a D-Bus
    /// string cannot, the bus itself refuses it.
    const CARRIES_RAW_BYTES: bool;

    /// Does the transport have the serial console? Only the RPC client does.
    const CONSOLE: bool = false;

    /// Does the transport freeze guests? Only the RPC client of the system connection will.
    const GUEST_FREEZE: bool = false;

    /// The connections the transport serves: libvirt-dbus the session one, the RPC client both.
    const CONNECTIONS: &'static [Connection];

    /// A backend that serves `world` for `connection`, with a transport in front of it.
    fn start(connection: Connection, world: World) -> Self;

    /// A backend that is not there: no service on the bus, no socket.
    fn absent(connection: Connection) -> Self;

    fn hypervisor(&self) -> &Self::Hv;

    /// What the backend received since it started, in order. For a backend that is absent, empty.
    /// Every `Call::Act`, every `ListDomains`, `DomainXml` and `DomainStats` is there; a backend
    /// that cannot tell `Call::Domain` from the reads it does inside a list need not record it.
    fn calls(&self) -> Vec<Call>;

    /// What the guest received on its console since it started (a transport with `CONSOLE`).
    fn console_received(&self) -> Vec<u8> {
        Vec::new()
    }

    /// Changes the machines behind the panel's back (somebody else edited or undefined one).
    fn change_world(&self, world: World);

    /// The guests whose file systems are frozen now (a transport with `GUEST_FREEZE`), sorted.
    fn frozen(&self) -> Vec<crate::uuid::DomainUuid> {
        Vec::new()
    }
}

/// The uuid of a sample domain, as the typed value.
pub(crate) fn uuid_of(domain: &crate::world::WorldDomain) -> crate::uuid::DomainUuid {
    crate::uuid::DomainUuid::parse(&domain.raw.uuid).unwrap()
}

/// The error of a call that must have failed; the suite is test code, so it may panic.
pub(crate) fn expect_err<T: std::fmt::Debug>(result: Result<T, HvError>) -> HvError {
    match result {
        Err(error) => error,
        Ok(value) => panic!("an error was expected, got {value:?}"),
    }
}

pub use act::*;
pub use console::*;
pub use guest::*;
pub use list::*;
pub use stats::*;
pub use xml::*;

/// One `#[test]` for each case of the contract, for the harness `$harness`.
#[macro_export]
macro_rules! hypervisor_contract {
    ($harness:ty) => {
        $crate::hypervisor_contract!(@cases $harness,
            list_gives_every_domain,
            list_is_sorted_by_uuid_and_stable,
            list_of_none_is_empty,
            list_sanitizes_hostile_names,
            list_accepts_exactly_the_bound,
            list_refuses_more_than_the_bound,
            list_refuses_a_bad_reply,
            list_reports_the_connection,
            absent_service_is_unavailable,
            console_is_a_capability_of_the_transport,
            console_gives_what_the_guest_prints,
            console_sends_what_is_typed,
            console_of_an_unknown_machine_is_not_found,
            console_of_a_machine_that_is_off_is_refused,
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
            domain_refuses_a_bad_reply,
            a_machine_goes_through_its_life,
            autostart_is_switched_on_and_off,
            an_action_only_touches_its_machine,
            a_refused_action_never_reaches_the_backend,
            an_action_on_a_machine_in_another_state_is_refused,
            an_action_on_a_machine_that_was_edited_is_refused,
            without_a_seen_definition_an_edit_does_not_stop_the_action,
            an_action_on_an_undefined_machine_is_not_found,
            an_action_on_an_absent_libvirt_is_unavailable,
            guest_freeze_is_a_capability_of_the_transport,
            a_running_guest_is_frozen_and_thawed,
            freezing_a_frozen_guest_is_refused_and_it_stays_frozen,
            one_thaw_thaws_and_the_next_one_finds_nothing,
            thawing_what_is_not_frozen_is_not_an_error,
            a_freeze_only_touches_its_machine,
            a_machine_that_is_off_is_not_frozen,
            a_paused_guest_is_not_frozen,
            a_guest_with_no_agent_is_not_frozen,
            a_thaw_that_cannot_reach_the_agent_says_so_and_leaves_it_frozen,
            a_guest_that_went_away_while_frozen_has_nothing_frozen,
            freezing_an_unknown_machine_is_not_found,
            freezing_on_an_absent_libvirt_is_unavailable
        );
    };
    (@cases $harness:ty, $($case:ident),+ $(,)?) => {
        $(
            #[test]
            fn $case() {
                $crate::contract::$case::<$harness>();
            }
        )+
    };
}
