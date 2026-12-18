//! Anti-TOCTOU for the actions (`docs/design/machines.md`, "Anti-TOCTOU"): what the user saw is
//! what is changed, or nothing is. An action is pinned to the uuid of the machine, to the state
//! the user saw and, when the user saw it, to the hash of its inactive XML. Right before acting
//! the machine is read again; the transports only accept a [`Verified`], which only
//! [`verify`] can make.

use crate::action::Action;
use crate::error::{HvError, Stale};
use crate::hypervisor::Hypervisor;
use crate::state::DomainState;
use crate::uuid::DomainUuid;
use crate::xml::{XmlHash, XmlKind};

/// A machine as the user saw it when they chose to act on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pin {
    uuid: DomainUuid,
    state: DomainState,
    /// Present when the user had the definition on screen: then a change of it is refused.
    xml: Option<XmlHash>,
}

impl Pin {
    pub fn new(uuid: DomainUuid, state: DomainState, xml: Option<XmlHash>) -> Self {
        Self { uuid, state, xml }
    }

    pub fn uuid(&self) -> DomainUuid {
        self.uuid
    }

    pub fn state(&self) -> DomainState {
        self.state
    }
}

/// An action that was checked against the live machine just now. A transport takes this and
/// nothing else, so no path reaches a change without the check.
#[derive(Debug, PartialEq, Eq)]
pub struct Verified {
    uuid: DomainUuid,
    action: Action,
}

impl Verified {
    pub fn uuid(&self) -> DomainUuid {
        self.uuid
    }

    pub fn action(&self) -> Action {
        self.action
    }
}

/// Reads the machine again and compares it with the pin. Nothing is sent to the machine.
///
/// An action that does not make sense in the pinned state is refused first, before any read.
pub fn verify(hv: &dyn Hypervisor, pin: &Pin, action: Action) -> Result<Verified, HvError> {
    if !action.allowed_in(pin.state) {
        return Err(HvError::Stale(Stale::NotAllowed));
    }
    let live = hv.domain(pin.uuid)?;
    if live.uuid() != pin.uuid {
        return Err(HvError::NotFound);
    }
    if live.state() != pin.state {
        return Err(HvError::Stale(Stale::State));
    }
    if let Some(seen) = pin.xml {
        let now = hv.domain_xml(pin.uuid, XmlKind::Inactive)?.hash();
        if now != seen {
            return Err(HvError::Stale(Stale::Xml));
        }
    }
    Ok(Verified {
        uuid: pin.uuid,
        action,
    })
}

/// Verifies, then acts. This is the one way to change a machine.
pub fn act(hv: &dyn Hypervisor, pin: &Pin, action: Action) -> Result<(), HvError> {
    let verified = verify(hv, pin, action)?;
    hv.apply(&verified)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeHypervisor;
    use crate::hypervisor::Call;
    use crate::world::{World, WorldDomain};
    use sysdeck_machine_spec::Connection;

    fn uuid() -> DomainUuid {
        DomainUuid::parse(&WorldDomain::sample(0).raw.uuid).unwrap()
    }

    fn fake(state: i32) -> FakeHypervisor {
        let mut world = World::sample(1);
        world.domains[0].raw.state = state;
        FakeHypervisor::new(Connection::Session, world)
    }

    fn hash(hv: &FakeHypervisor) -> XmlHash {
        hv.domain_xml(uuid(), XmlKind::Inactive).unwrap().hash()
    }

    #[test]
    fn a_pin_that_still_holds_is_verified_and_acted_on() {
        let hv = fake(5);
        let pin = Pin::new(uuid(), DomainState::ShutOff, Some(hash(&hv)));
        let verified = verify(&hv, &pin, Action::Start).unwrap();
        assert_eq!(
            (verified.uuid(), verified.action()),
            (uuid(), Action::Start)
        );
        act(&hv, &pin, Action::Start).unwrap();
        assert_eq!(hv.domain(uuid()).unwrap().state(), DomainState::Running);
    }

    #[test]
    fn an_action_that_makes_no_sense_for_the_pinned_state_reads_nothing() {
        let hv = fake(5);
        let pin = Pin::new(uuid(), DomainState::ShutOff, None);
        assert_eq!(
            act(&hv, &pin, Action::Shutdown),
            Err(HvError::Stale(Stale::NotAllowed))
        );
        assert!(hv.calls().is_empty());
    }

    #[test]
    fn a_machine_in_another_state_than_the_pinned_one_is_refused() {
        let hv = fake(1);
        let pin = Pin::new(uuid(), DomainState::ShutOff, None);
        assert_eq!(
            act(&hv, &pin, Action::Start),
            Err(HvError::Stale(Stale::State))
        );
        assert!(hv.calls().iter().all(|call| !call.changes()));
    }

    #[test]
    fn a_definition_that_changed_since_it_was_seen_is_refused() {
        let hv = fake(5);
        let pin = Pin::new(uuid(), DomainState::ShutOff, Some(hash(&hv)));
        let mut world = World::sample(1);
        world.domains[0]
            .xml_inactive
            .extend_from_slice(b"<!-- edited -->");
        hv.set_world(world);
        assert_eq!(
            act(&hv, &pin, Action::Start),
            Err(HvError::Stale(Stale::Xml))
        );
        assert!(hv.calls().iter().all(|call| !call.changes()));
    }

    #[test]
    fn without_a_seen_definition_only_the_state_is_pinned() {
        let hv = fake(5);
        let pin = Pin::new(uuid(), DomainState::ShutOff, None);
        let mut world = World::sample(1);
        world.domains[0]
            .xml_inactive
            .extend_from_slice(b"<!-- edited -->");
        hv.set_world(world);
        assert_eq!(act(&hv, &pin, Action::Start), Ok(()));
        assert!(
            !hv.calls()
                .contains(&Call::DomainXml(uuid(), XmlKind::Inactive))
        );
    }

    #[test]
    fn a_machine_that_was_undefined_is_not_found_and_nothing_is_sent() {
        let hv = fake(5);
        let pin = Pin::new(uuid(), DomainState::ShutOff, None);
        hv.set_world(World::default());
        assert_eq!(act(&hv, &pin, Action::Start), Err(HvError::NotFound));
        assert!(hv.calls().iter().all(|call| !call.changes()));
    }

    /// A transport that answers for another machine than the one asked about.
    struct Liar(FakeHypervisor);

    impl Hypervisor for Liar {
        fn connection(&self) -> Connection {
            self.0.connection()
        }
        fn capabilities(&self) -> crate::hypervisor::Capabilities {
            self.0.capabilities()
        }
        fn list_domains(&self) -> Result<Vec<crate::info::DomainInfo>, HvError> {
            self.0.list_domains()
        }
        fn domain(&self, _: DomainUuid) -> Result<crate::info::DomainInfo, HvError> {
            let other = DomainUuid::parse(&WorldDomain::sample(1).raw.uuid).unwrap();
            self.0.domain(other)
        }
        fn domain_xml(
            &self,
            uuid: DomainUuid,
            kind: XmlKind,
        ) -> Result<crate::xml::DomainXml, HvError> {
            self.0.domain_xml(uuid, kind)
        }
        fn domain_stats(&self) -> Result<Vec<crate::info::DomainStats>, HvError> {
            self.0.domain_stats()
        }
        fn apply(&self, verified: &Verified) -> Result<(), HvError> {
            self.0.apply(verified)
        }
    }

    #[test]
    fn an_answer_for_another_machine_is_not_the_pinned_one() {
        let liar = Liar(FakeHypervisor::new(Connection::Session, World::sample(2)));
        let pin = Pin::new(uuid(), DomainState::ShutOff, None);
        assert_eq!(act(&liar, &pin, Action::Start), Err(HvError::NotFound));
        assert!(liar.0.calls().iter().all(|call| !call.changes()));
    }

    #[test]
    fn the_pin_tells_what_it_holds() {
        let pin = Pin::new(uuid(), DomainState::Paused, None);
        assert_eq!((pin.uuid(), pin.state()), (uuid(), DomainState::Paused));
    }
}
