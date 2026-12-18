//! A fake `org.libvirt` on a private bus: the objects of libvirt-dbus that the reads need,
//! serving a `World`, and recording what it was asked.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use sysdeck_libvirt::{Action, Call, DomainUuid, World, XmlKind};
use zbus::{ObjectServer, OwnedObjectPath, OwnedVariant, Variant};

pub const DOMAIN_PREFIX: &str = "/org/libvirt/QEMU/domain/_";

#[derive(Default)]
pub struct Shared {
    pub world: Mutex<World>,
    pub calls: Mutex<Vec<Call>>,
    /// How many times the property `UUID` of a domain was read: one for each domain asked about.
    pub domains_read: AtomicUsize,
}

impl Shared {
    fn record(&self, call: Call) {
        self.calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(call);
    }

    pub fn path_of(index: usize) -> String {
        format!("{DOMAIN_PREFIX}{index}")
    }
}

#[derive(zbus::DBusError, Debug)]
#[zbus(prefix = "org.libvirt")]
pub enum LibvirtError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Error(String),
}

fn no_domain() -> LibvirtError {
    LibvirtError::Error("Domain not found: no domain with matching uuid".into())
}

pub struct FakeConnect(pub Arc<Shared>);

#[zbus::interface(name = "org.libvirt.Connect")]
impl FakeConnect {
    #[zbus(name = "ListDomains")]
    fn list_domains(&self, flags: u32) -> Vec<OwnedObjectPath> {
        let world = self.0.world.lock().unwrap_or_else(|p| p.into_inner());
        self.0.record(if flags == 1 {
            Call::DomainStats
        } else {
            Call::ListDomains
        });
        world
            .domains
            .iter()
            .enumerate()
            .filter(|(_, d)| flags != 1 || d.raw.is_active())
            .map(|(i, _)| owned(&Shared::path_of(i)))
            .collect()
    }

    #[zbus(name = "DomainLookupByUUID")]
    fn lookup(&self, uuid: String) -> Result<OwnedObjectPath, LibvirtError> {
        let world = self.0.world.lock().unwrap_or_else(|p| p.into_inner());
        world
            .domains
            .iter()
            .position(|d| d.raw.uuid == uuid)
            .map(|i| owned(&Shared::path_of(i)))
            .ok_or_else(no_domain)
    }
}

fn owned(path: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(path).expect("a path of the fake is valid")
}

pub struct FakeDomain {
    pub shared: Arc<Shared>,
    pub index: usize,
}

impl FakeDomain {
    fn with<T>(
        &self,
        f: impl FnOnce(&sysdeck_libvirt::WorldDomain) -> T,
    ) -> Result<T, LibvirtError> {
        let world = self.shared.world.lock().unwrap_or_else(|p| p.into_inner());
        world.domains.get(self.index).map(f).ok_or_else(no_domain)
    }
}

impl FakeDomain {
    /// What libvirt does for `action`, recorded as the call that changes something.
    fn change(&self, action: Action) -> Result<(), LibvirtError> {
        let mut world = self.shared.world.lock().unwrap_or_else(|p| p.into_inner());
        let domain = world.domains.get_mut(self.index).ok_or_else(no_domain)?;
        if let Ok(uuid) = DomainUuid::parse(&domain.raw.uuid) {
            self.shared.record(Call::Act(uuid, action));
        }
        if domain.perform(action) {
            Ok(())
        } else {
            Err(LibvirtError::Error(
                "Requested operation is not valid".into(),
            ))
        }
    }
}

fn number(value: u64) -> OwnedVariant {
    OwnedVariant::try_from(Variant::U64(value)).expect("a number can be a variant")
}

#[zbus::interface(name = "org.libvirt.Domain")]
impl FakeDomain {
    #[zbus(property, name = "Name")]
    fn name(&self) -> zbus::fdo::Result<String> {
        self.with(|d| d.raw.name.clone())
            .map_err(|_| zbus::fdo::Error::Failed("gone".into()))
    }

    #[zbus(property, name = "UUID")]
    fn uuid(&self) -> zbus::fdo::Result<String> {
        self.shared.domains_read.fetch_add(1, Ordering::SeqCst);
        self.with(|d| d.raw.uuid.clone())
            .map_err(|_| zbus::fdo::Error::Failed("gone".into()))
    }

    #[zbus(property, name = "Autostart")]
    fn autostart(&self) -> bool {
        self.with(|d| d.raw.autostart).unwrap_or(false)
    }

    #[zbus(property, name = "Persistent")]
    fn persistent(&self) -> bool {
        self.with(|d| d.raw.persistent).unwrap_or(false)
    }

    #[zbus(property, name = "Autostart")]
    fn set_autostart(&mut self, on: bool) -> zbus::fdo::Result<()> {
        self.change(Action::Autostart(on))
            .map_err(|_| zbus::fdo::Error::Failed("Requested operation is not valid".into()))
    }

    #[zbus(name = "Create")]
    fn create(&self, _flags: u32) -> Result<(), LibvirtError> {
        self.change(Action::Start)
    }

    #[zbus(name = "Shutdown")]
    fn shutdown(&self, _flags: u32) -> Result<(), LibvirtError> {
        self.change(Action::Shutdown)
    }

    #[zbus(name = "Destroy")]
    fn destroy(&self, _flags: u32) -> Result<(), LibvirtError> {
        self.change(Action::ForceOff)
    }

    #[zbus(name = "Reboot")]
    fn reboot(&self, _flags: u32) -> Result<(), LibvirtError> {
        self.change(Action::Reboot)
    }

    #[zbus(name = "Suspend")]
    fn suspend(&self) -> Result<(), LibvirtError> {
        self.change(Action::Suspend)
    }

    #[zbus(name = "Resume")]
    fn resume(&self) -> Result<(), LibvirtError> {
        self.change(Action::Resume)
    }

    #[zbus(name = "GetState")]
    fn get_state(&self, _flags: u32) -> Result<(i32, i32), LibvirtError> {
        self.with(|d| (d.raw.state, 0))
    }

    #[zbus(name = "GetStats")]
    fn get_stats(
        &self,
        groups: u32,
        _flags: u32,
    ) -> Result<HashMap<String, OwnedVariant>, LibvirtError> {
        let mut out = HashMap::new();
        let d = self.with(Clone::clone)?;
        if groups & 8 != 0 {
            out.insert("vcpu.maximum".into(), number(u64::from(d.raw.vcpus)));
        }
        if groups & 4 != 0 {
            out.insert("balloon.maximum".into(), number(d.raw.memory_kib));
            if let Some(current) = d.stats.balloon_kib {
                out.insert("balloon.current".into(), number(current));
            }
        }
        if groups & 2 != 0 {
            out.insert("cpu.time".into(), number(d.stats.cpu_time_ns));
        }
        if groups & 32 != 0 {
            out.insert("block.0.rd.bytes".into(), number(d.stats.disk_read_bytes));
            out.insert("block.0.wr.bytes".into(), number(d.stats.disk_write_bytes));
        }
        if groups & 16 != 0 {
            out.insert("net.0.rx.bytes".into(), number(d.stats.net_rx_bytes));
            out.insert("net.0.tx.bytes".into(), number(d.stats.net_tx_bytes));
        }
        Ok(out)
    }

    #[zbus(name = "GetXMLDesc")]
    fn get_xml_desc(&self, flags: u32) -> Result<String, LibvirtError> {
        let d = self.with(Clone::clone)?;
        let kind = if flags & 2 != 0 {
            XmlKind::Inactive
        } else {
            XmlKind::Live
        };
        if let Ok(uuid) = DomainUuid::parse(&d.raw.uuid) {
            self.shared.record(Call::DomainXml(uuid, kind));
        }
        let bytes = match kind {
            XmlKind::Inactive => d.xml_inactive,
            XmlKind::Live => d.xml_live,
        };
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// Serves the objects for `count` domains, replacing those that were there.
pub async fn serve_domains(
    objects: &ObjectServer,
    shared: &Arc<Shared>,
    before: usize,
    count: usize,
) {
    for index in 0..before {
        let _ = objects
            .remove::<FakeDomain, _>(Shared::path_of(index).as_str())
            .await;
    }
    for index in 0..count {
        let domain = FakeDomain {
            shared: shared.clone(),
            index,
        };
        objects
            .at(Shared::path_of(index).as_str(), domain)
            .await
            .expect("serve a domain of the fake");
    }
}
