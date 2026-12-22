//! An in-memory `Hypervisor`: the panel's tests use it, and the contract suite runs against it
//! first. It answers from a [`World`] through the same checks as the real transports.

use crate::error::{HvError, Unavailable};
use crate::hypervisor::{Call, Capabilities, Hypervisor};
use crate::info::{DomainInfo, DomainStats};
use crate::pin::Verified;
use crate::uuid::DomainUuid;
use crate::wire;
use crate::world::{World, WorldDomain};
use crate::xml::{DomainXml, XmlKind};
use std::sync::Mutex;
use sysdeck_machine_spec::Connection;

pub struct FakeHypervisor {
    connection: Connection,
    world: Mutex<World>,
    absent: Option<Unavailable>,
    calls: Mutex<Vec<Call>>,
}

impl FakeHypervisor {
    pub fn new(connection: Connection, world: World) -> Self {
        Self {
            connection,
            world: Mutex::new(world),
            absent: None,
            calls: Mutex::new(Vec::new()),
        }
    }

    /// A libvirt that is not there: every call answers `Unavailable` and reaches nothing.
    pub fn absent(connection: Connection, reason: Unavailable) -> Self {
        Self {
            absent: Some(reason),
            ..Self::new(connection, World::default())
        }
    }

    /// What the backend saw, in order.
    pub fn calls(&self) -> Vec<Call> {
        lock(&self.calls).clone()
    }

    /// Replaces the world, as if the machines changed behind the panel's back.
    pub fn set_world(&self, world: World) {
        *lock(&self.world) = world;
    }

    /// The domains whose file systems are frozen now, sorted.
    pub fn frozen(&self) -> Vec<DomainUuid> {
        let mut frozen: Vec<DomainUuid> = lock(&self.world)
            .domains
            .iter()
            .filter(|d| d.frozen)
            .filter_map(|d| DomainUuid::parse(&d.raw.uuid).ok())
            .collect();
        frozen.sort();
        frozen
    }

    fn enter(&self, call: Call) -> Result<(), HvError> {
        if let Some(reason) = self.absent {
            return Err(HvError::Unavailable(reason));
        }
        lock(&self.calls).push(call);
        Ok(())
    }
}

fn is(domain: &WorldDomain, uuid: DomainUuid) -> bool {
    DomainUuid::parse(&domain.raw.uuid).is_ok_and(|u| u == uuid)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Hypervisor for FakeHypervisor {
    fn connection(&self) -> Connection {
        self.connection
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            console: false,
            bulk_stats: true,
            guest_freeze: true,
        }
    }

    fn list_domains(&self) -> Result<Vec<DomainInfo>, HvError> {
        self.enter(Call::ListDomains)?;
        let raw = lock(&self.world)
            .domains
            .iter()
            .map(|d| d.raw.clone())
            .collect();
        wire::domains(raw)
    }

    fn domain(&self, uuid: DomainUuid) -> Result<DomainInfo, HvError> {
        self.enter(Call::Domain(uuid))?;
        let world = lock(&self.world);
        world
            .domains
            .iter()
            .find(|d| is(d, uuid))
            .ok_or(HvError::NotFound)?
            .raw
            .clone()
            .into_info()
    }

    fn apply(&self, verified: &Verified) -> Result<(), HvError> {
        self.enter(Call::Act(verified.uuid(), verified.action()))?;
        let mut world = lock(&self.world);
        let domain = world
            .domains
            .iter_mut()
            .find(|d| is(d, verified.uuid()))
            .ok_or(HvError::NotFound)?;
        if domain.perform(verified.action()) {
            Ok(())
        } else {
            Err(HvError::failed("Requested operation is not valid"))
        }
    }

    fn domain_xml(&self, uuid: DomainUuid, kind: XmlKind) -> Result<DomainXml, HvError> {
        self.enter(Call::DomainXml(uuid, kind))?;
        let world = lock(&self.world);
        let domain = world
            .domains
            .iter()
            .find(|d| is(d, uuid))
            .ok_or(HvError::NotFound)?;
        match kind {
            XmlKind::Inactive => DomainXml::new(&domain.xml_inactive),
            XmlKind::Live => DomainXml::new(&domain.xml_live),
        }
    }

    fn domain_stats(&self) -> Result<Vec<DomainStats>, HvError> {
        self.enter(Call::DomainStats)?;
        let raw = lock(&self.world)
            .domains
            .iter()
            .filter(|d| d.raw.is_active())
            .map(WorldDomain::raw_stats)
            .collect::<Vec<_>>();
        wire::stats(raw)
    }

    fn freeze_guest(&self, uuid: DomainUuid) -> Result<u32, HvError> {
        self.enter(Call::FreezeGuest(uuid))?;
        lock(&self.world)
            .domains
            .iter_mut()
            .find(|d| is(d, uuid))
            .ok_or(HvError::NotFound)?
            .freeze()
    }

    fn thaw_guest(&self, uuid: DomainUuid) -> Result<u32, HvError> {
        self.enter(Call::ThawGuest(uuid))?;
        lock(&self.world)
            .domains
            .iter_mut()
            .find(|d| is(d, uuid))
            .ok_or(HvError::NotFound)?
            .thaw()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_declares_what_it_can_do() {
        let fake = FakeHypervisor::new(Connection::System, World::default());
        assert_eq!(fake.connection(), Connection::System);
        let caps = fake.capabilities();
        assert!(caps.bulk_stats);
        assert!(!caps.console);
    }

    #[test]
    fn an_absent_libvirt_records_nothing_and_says_why() {
        let fake = FakeHypervisor::absent(Connection::Session, Unavailable::NotRunning);
        assert_eq!(
            fake.list_domains(),
            Err(HvError::Unavailable(Unavailable::NotRunning))
        );
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn the_world_can_change_under_the_panel() {
        let fake = FakeHypervisor::new(Connection::Session, World::sample(2));
        assert_eq!(fake.list_domains().map(|l| l.len()), Ok(2));
        fake.set_world(World::sample(1));
        assert_eq!(fake.list_domains().map(|l| l.len()), Ok(1));
        assert_eq!(fake.calls(), [Call::ListDomains, Call::ListDomains]);
    }
}
