//! What a job of the panel does with the hypervisor, on a thread that may block: read the list,
//! or read one machine. Nothing here changes a machine.

use crate::detail::{self, Detail};
use sysdeck_libvirt::{
    Action, Console, DomainInfo, DomainUuid, HvError, Hypervisor, Pin, XmlKind, act,
};
use sysdeck_machine_spec::Connection;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    List,
    /// One machine, by uuid: never by a name taken from text.
    Detail(DomainUuid),
    /// Changes one machine: the machine as the user saw it, and what to do to it.
    Act(Pin, Action),
}

/// What the XML of a machine gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    Shown(Detail),
    /// libvirt answered and the XML does not fit what the panel can read.
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    List(Result<Vec<DomainInfo>, HvError>),
    Detail(DomainUuid, Result<Read, HvError>),
    /// How the action ended (a pin that no longer holds is an error and nothing was sent), and the
    /// list as it is after it.
    Acted(
        Action,
        Result<(), HvError>,
        Result<Vec<DomainInfo>, HvError>,
    ),
}

/// An answer, and the connection that was asked: what comes back to the panel names it, so that a
/// slow answer of one connection never lands in the other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tagged {
    pub connection: Connection,
    pub reply: Reply,
}

/// The console that a job opened, or why it could not: not a `Reply`, because a console is a pair
/// of running streams that are neither cloned nor compared.
#[derive(Debug)]
pub struct Opened {
    pub connection: Connection,
    /// What the tab will be called.
    pub name: String,
    pub result: Result<Console, HvError>,
}

pub fn run(hypervisor: &dyn Hypervisor, request: Request) -> Reply {
    match request {
        Request::List => Reply::List(hypervisor.list_domains()),
        Request::Act(pin, action) => {
            let outcome = act(hypervisor, &pin, action);
            Reply::Acted(action, outcome, hypervisor.list_domains())
        }
        Request::Detail(uuid) => Reply::Detail(uuid, read(hypervisor, uuid)),
    }
}

/// The configuration of the next boot, which is what the pin of a later action will hash.
fn read(hypervisor: &dyn Hypervisor, uuid: DomainUuid) -> Result<Read, HvError> {
    let xml = hypervisor.domain_xml(uuid, XmlKind::Inactive)?;
    Ok(detail::of(&xml).map_or(Read::Unreadable, Read::Shown))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sysdeck_libvirt::{DomainState, FakeHypervisor, Unavailable, World, WorldDomain};
    use sysdeck_machine_spec::Connection;

    fn fake(world: World) -> FakeHypervisor {
        FakeHypervisor::new(Connection::Session, world)
    }

    fn uuid(index: usize) -> DomainUuid {
        DomainUuid::parse(&WorldDomain::sample(index).raw.uuid).unwrap()
    }

    #[test]
    fn an_act_request_acts_on_the_pinned_machine_and_reads_the_list_after() {
        let hv = fake(World::sample(2));
        let pin = Pin::new(uuid(0), DomainState::ShutOff, None);
        let reply = run(&hv, Request::Act(pin, Action::Start));
        let Reply::Acted(Action::Start, Ok(()), Ok(list)) = reply else {
            panic!("{reply:?}");
        };
        let started = list.iter().find(|m| m.uuid() == uuid(0)).unwrap();
        assert_eq!(started.state(), DomainState::Running);
        assert_eq!(hv.calls().last(), Some(&sysdeck_libvirt::Call::ListDomains));
    }

    #[test]
    fn an_act_on_a_machine_that_changed_sends_nothing_and_says_why() {
        let hv = fake(World::sample(1));
        let pin = Pin::new(uuid(0), DomainState::Running, None);
        let reply = run(&hv, Request::Act(pin, Action::Shutdown));
        assert!(matches!(
            reply,
            Reply::Acted(_, Err(HvError::Stale(_)), Ok(_))
        ));
        assert!(hv.calls().iter().all(|call| !call.changes()));
    }

    #[test]
    fn a_list_request_lists() {
        let reply = run(&fake(World::sample(2)), Request::List);
        assert!(matches!(reply, Reply::List(Ok(list)) if list.len() == 2));
    }

    #[test]
    fn a_detail_request_reads_the_inactive_xml_of_that_uuid() {
        let hv = fake(World::sample(2));
        let reply = run(&hv, Request::Detail(uuid(1)));
        assert!(
            matches!(&reply, Reply::Detail(u, Ok(_)) if *u == uuid(1)),
            "{reply:?}"
        );
        assert_eq!(
            hv.calls(),
            [sysdeck_libvirt::Call::DomainXml(uuid(1), XmlKind::Inactive)]
        );
    }

    #[test]
    fn an_xml_the_panel_cannot_read_is_said_so() {
        let mut world = World::sample(1);
        world.domains[0].xml_inactive = b"<domain type='kvm'>".to_vec();
        let reply = run(&fake(world), Request::Detail(uuid(0)));
        assert_eq!(reply, Reply::Detail(uuid(0), Ok(Read::Unreadable)));
    }

    #[test]
    fn an_undefined_machine_is_not_found_and_an_absent_libvirt_is_unavailable() {
        let reply = run(&fake(World::sample(1)), Request::Detail(uuid(5)));
        assert_eq!(reply, Reply::Detail(uuid(5), Err(HvError::NotFound)));
        let absent = FakeHypervisor::absent(Connection::Session, Unavailable::NotInstalled);
        assert_eq!(
            run(&absent, Request::List),
            Reply::List(Err(HvError::Unavailable(Unavailable::NotInstalled)))
        );
    }
}
