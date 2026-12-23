//! `Hypervisor` over libvirt-dbus: `org.libvirt` on the session bus, `qemu:///session` only.
//!
//! zbus is asynchronous; the trait is blocking, so every call runs under `zbus::block_on`. The
//! panel calls the trait from a job on a thread that may block (`spawn_blocking`), never from
//! the thread that draws.

use crate::convert::{self, Dict};
use crate::errors::from_zbus;
use crate::names::{
    CONNECT, CONNECT_PATH, DOMAIN, LIST_ACTIVE, LIST_ALL, PROPERTIES, SERVICE, STATS_COUNTERS,
    STATS_SIZE, XML_INACTIVE, XML_LIVE, domain_path,
};
use std::sync::OnceLock;
use sysdeck_libvirt::wire::{self, RawDomain, RawStats};
use sysdeck_libvirt::{
    Action, Capabilities, DomainInfo, DomainStats, DomainUuid, DomainXml, HvError, Hypervisor,
    Unavailable, Verified, XmlKind,
};
use sysdeck_machine_spec::Connection as Which;
use zbus::connection::Builder;
use zbus::export::serde::Serialize;
use zbus::wire::DynamicDeserialize;
use zbus::{Connection, DynamicType, OwnedObjectPath, OwnedVariant, Proxy, Variant, block_on};

/// Which bus to connect to, on the first call.
enum Target {
    Session,
    Address(String),
}

pub struct DbusHypervisor {
    target: Target,
    /// Connected by the first call, on the thread that makes it: building the panel never blocks.
    bus: OnceLock<Connection>,
}

impl DbusHypervisor {
    /// Talks to `org.libvirt` on the session bus. Whether the bus and the service are there is
    /// learned by the first call, which answers `Unavailable` if they are not.
    pub fn session() -> Self {
        Self {
            target: Target::Session,
            bus: OnceLock::new(),
        }
    }

    /// The same on the bus at `address` (a private one, in the tests).
    pub fn at(address: &str) -> Self {
        Self {
            target: Target::Address(address.to_owned()),
            bus: OnceLock::new(),
        }
    }

    /// The same on a bus that is already connected.
    pub fn on(bus: Connection) -> Self {
        Self {
            target: Target::Session,
            bus: OnceLock::from(bus),
        }
    }

    async fn bus(&self) -> Result<&Connection, HvError> {
        if let Some(bus) = self.bus.get() {
            return Ok(bus);
        }
        let builder = match &self.target {
            Target::Session => Builder::session(),
            Target::Address(address) => Builder::address(address.as_str()),
        };
        // Whatever stops the connection, there is no bus to talk to.
        let bus = builder
            .build()
            .await
            .map_err(|_| HvError::Unavailable(Unavailable::NotRunning))?;
        Ok(self.bus.get_or_init(|| bus))
    }

    async fn call<B, R>(
        &self,
        path: &str,
        interface: &str,
        method: &'static str,
        body: &B,
    ) -> Result<R, HvError>
    where
        B: Serialize + DynamicType,
        R: for<'d> DynamicDeserialize<'d>,
    {
        let proxy = Proxy::new(
            self.bus().await?,
            SERVICE,
            path.to_owned(),
            interface.to_owned(),
        )
        .await
        .map_err(|e| from_zbus(&e))?;
        proxy.call(method, body).await.map_err(|e| from_zbus(&e))
    }

    async fn list(&self, flags: u32) -> Result<Vec<String>, HvError> {
        let paths: Vec<OwnedObjectPath> = self
            .call(CONNECT_PATH, CONNECT, "ListDomains", &(flags,))
            .await?;
        // The count first: nothing is asked for a list that is too long.
        wire::check_domain_count(paths.len())?;
        paths.iter().map(domain_path).collect()
    }

    async fn stats_of(&self, path: &str, groups: u32) -> Result<Dict, HvError> {
        self.call(path, DOMAIN, "GetStats", &(groups, 0u32)).await
    }

    async fn raw_domain(&self, path: &str) -> Result<RawDomain, HvError> {
        let props: Dict = self.call(path, PROPERTIES, "GetAll", &(DOMAIN,)).await?;
        let props = convert::properties(&props)?;
        let (state, _reason): (i32, i32) = self.call(path, DOMAIN, "GetState", &(0u32,)).await?;
        let (vcpus, memory_kib) = convert::size(&self.stats_of(path, STATS_SIZE).await?)?;
        Ok(RawDomain {
            uuid: props.uuid,
            name: props.name,
            state,
            vcpus,
            memory_kib,
            autostart: props.autostart,
            persistent: props.persistent,
        })
    }

    async fn raw_stats(&self, path: &str) -> Result<RawStats, HvError> {
        let uuid: OwnedVariant = self
            .call(path, PROPERTIES, "Get", &(DOMAIN, "UUID"))
            .await?;
        let c = convert::counters(&self.stats_of(path, STATS_COUNTERS).await?)?;
        Ok(RawStats {
            uuid: convert::text(&uuid)?,
            cpu_time_ns: c.cpu_time_ns,
            balloon_kib: c.balloon_kib,
            disk_read_bytes: c.disk_read_bytes,
            disk_write_bytes: c.disk_write_bytes,
            net_rx_bytes: c.net_rx_bytes,
            net_tx_bytes: c.net_tx_bytes,
        })
    }

    async fn all_domains(&self) -> Result<Vec<DomainInfo>, HvError> {
        let mut raw = Vec::new();
        for path in self.list(LIST_ALL).await? {
            raw.push(self.raw_domain(&path).await?);
        }
        wire::domains(raw)
    }

    /// The object of a domain, by its uuid: never by a name.
    async fn lookup(&self, uuid: DomainUuid) -> Result<String, HvError> {
        let found: OwnedObjectPath = self
            .call(
                CONNECT_PATH,
                CONNECT,
                "DomainLookupByUUID",
                &(uuid.to_string(),),
            )
            .await?;
        domain_path(&found)
    }

    async fn one(&self, uuid: DomainUuid) -> Result<DomainInfo, HvError> {
        let path = self.lookup(uuid).await?;
        self.raw_domain(&path).await?.into_info()
    }

    async fn xml(&self, uuid: DomainUuid, kind: XmlKind) -> Result<DomainXml, HvError> {
        let flags = match kind {
            XmlKind::Inactive => XML_INACTIVE,
            XmlKind::Live => XML_LIVE,
        };
        let path = self.lookup(uuid).await?;
        let xml: String = self.call(&path, DOMAIN, "GetXMLDesc", &(flags,)).await?;
        DomainXml::new(xml.as_bytes())
    }

    async fn change(&self, verified: &Verified) -> Result<(), HvError> {
        let path = self.lookup(verified.uuid()).await?;
        let (method, flags) = match verified.action() {
            Action::Start => ("Create", true),
            Action::Shutdown => ("Shutdown", true),
            Action::ForceOff => ("Destroy", true),
            Action::Reboot => ("Reboot", true),
            Action::Suspend => ("Suspend", false),
            Action::Resume => ("Resume", false),
            Action::Autostart(on) => return self.set_autostart(&path, on).await,
        };
        if flags {
            self.call::<_, ()>(&path, DOMAIN, method, &(0u32,)).await
        } else {
            self.call::<_, ()>(&path, DOMAIN, method, &()).await
        }
    }

    async fn set_autostart(&self, path: &str, on: bool) -> Result<(), HvError> {
        let body = (DOMAIN, "Autostart", Variant::Bool(on));
        self.call::<_, ()>(path, PROPERTIES, "Set", &body).await
    }

    async fn all_stats(&self) -> Result<Vec<DomainStats>, HvError> {
        let mut raw = Vec::new();
        for path in self.list(LIST_ACTIVE).await? {
            raw.push(self.raw_stats(&path).await?);
        }
        wire::stats(raw)
    }
}

impl Hypervisor for DbusHypervisor {
    fn connection(&self) -> Which {
        Which::Session
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            // libvirt-dbus has no OpenConsole; only the RPC client reaches the serial console.
            console: false,
            bulk_stats: false,
            // libvirt-dbus is the session connection: the freeze of backups is of the system one.
            guest_freeze: false,
        }
    }

    fn list_domains(&self) -> Result<Vec<DomainInfo>, HvError> {
        block_on(self.all_domains())
    }

    fn domain(&self, uuid: DomainUuid) -> Result<DomainInfo, HvError> {
        block_on(self.one(uuid))
    }

    fn apply(&self, verified: &Verified) -> Result<(), HvError> {
        block_on(self.change(verified))
    }

    fn domain_xml(&self, uuid: DomainUuid, kind: XmlKind) -> Result<DomainXml, HvError> {
        block_on(self.xml(uuid, kind))
    }

    fn domain_stats(&self) -> Result<Vec<DomainStats>, HvError> {
        block_on(self.all_stats())
    }
}
