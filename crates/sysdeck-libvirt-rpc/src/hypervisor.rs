//! `Hypervisor` over our own RPC client. The connection is made by the first call, on the thread
//! that makes it, and made again by the next call after one that broke it: one attempt each, never
//! a loop. The calls are blocking, as the trait says; the panel runs them in a job.

use std::{
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::Duration,
};

use sysdeck_libvirt::{
    Action, Capabilities, Console, DomainInfo, DomainStats, DomainUuid, DomainXml, HvError,
    Hypervisor, Unavailable, Verified, XmlKind,
    limits::{MAX_DOMAINS, MAX_XML_BYTES},
    wire,
};
use sysdeck_machine_spec::Connection as Which;

use crate::{
    connection::{Connection, Mode},
    console,
    describe::{raw_domain, raw_stats},
    hv_error::{map, map_guest},
    protocol::{SYSTEM_SOCKET, flags},
    unix::{DEFAULT_BUDGET, Timed, connect_at, system_socket},
};

/// What the list needs of each domain: its state and its size.
const LIST_STATS: u32 = flags::STATS_STATE | flags::STATS_BALLOON | flags::STATS_VCPU;
/// What the counters need: the four groups that carry them.
const COUNTER_STATS: u32 =
    flags::STATS_CPU_TOTAL | flags::STATS_BALLOON | flags::STATS_INTERFACE | flags::STATS_BLOCK;
/// No filter flag selects every domain, active or not (`virDomainObjListExport`).
const EVERY_DOMAIN: u32 = 0;

struct Target {
    socket: PathBuf,
    /// Who must own the other end of the socket.
    owner: u32,
    which: Which,
    budget: Duration,
    mode: Mode,
}

pub struct RpcHypervisor {
    target: Target,
    link: Mutex<Option<Connection<Timed>>>,
}

impl RpcHypervisor {
    /// `qemu:///system` on the socket of the daemon, which must belong to root.
    pub fn system() -> Self {
        Self::at(Path::new(SYSTEM_SOCKET), 0, Which::System, DEFAULT_BUDGET)
    }

    /// `qemu:///system` on the **read-only** socket of the daemon: it refuses everything that changes
    /// something (what the administrator uses to read a machine, such as `pin`).
    pub fn system_read_only() -> Self {
        Self::at_mode(
            system_socket(Mode::ReadOnly),
            0,
            Which::System,
            DEFAULT_BUDGET,
            Mode::ReadOnly,
        )
    }

    /// The same on the socket at `socket`, owned by `owner` (a private one, in the tests).
    pub fn at(socket: &Path, owner: u32, which: Which, budget: Duration) -> Self {
        Self::at_mode(socket, owner, which, budget, Mode::ReadWrite)
    }

    fn at_mode(socket: &Path, owner: u32, which: Which, budget: Duration, mode: Mode) -> Self {
        Self {
            target: Target {
                socket: socket.to_owned(),
                owner,
                which,
                budget,
                mode,
            },
            link: Mutex::new(None),
        }
    }

    fn uri(&self) -> &'static str {
        match self.target.which {
            Which::System => "qemu:///system",
            Which::Session => "qemu:///session",
        }
    }

    fn connect(&self) -> Result<Connection<Timed>, HvError> {
        let target = &self.target;
        connect_at(
            &target.socket,
            target.owner,
            self.uri(),
            target.mode,
            target.budget,
        )
        .map_err(map)
    }

    /// Runs `read` on the connection, making it first if there is none. A connection that the
    /// call broke is dropped, so the next call starts again. The connection is made without
    /// the lock held: making it can take its whole budget, and polkit up to two minutes, and
    /// the other calls would wait on the lock all that time (finding A-61 of the audit).
    fn with<T>(
        &self,
        read: impl FnOnce(&mut Connection<Timed>) -> Result<T, HvError>,
    ) -> Result<T, HvError> {
        let missing = self
            .link
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_none();
        let fresh = if missing { Some(self.connect()?) } else { None };
        let mut link = self.link.lock().unwrap_or_else(PoisonError::into_inner);
        if link.is_none() {
            *link = fresh;
        }
        if link.is_none() {
            // Another call dropped the connection meanwhile.
            *link = Some(self.connect()?);
        }
        let Some(connection) = link.as_mut() else {
            return Err(HvError::Unavailable(Unavailable::NotRunning));
        };
        let outcome = read(connection);
        if connection.is_broken() {
            *link = None;
        }
        outcome
    }
}

impl Hypervisor for RpcHypervisor {
    fn connection(&self) -> Which {
        self.target.which
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            console: true,
            bulk_stats: true,
            guest_freeze: true,
        }
    }

    fn list_domains(&self) -> Result<Vec<DomainInfo>, HvError> {
        self.with(|c| {
            let records = c
                .domain_stats(&[], LIST_STATS, EVERY_DOMAIN, MAX_DOMAINS)
                .map_err(map)?;
            let autostart = c
                .uuids_of(flags::LIST_AUTOSTART, MAX_DOMAINS)
                .map_err(map)?;
            let persistent = c
                .uuids_of(flags::LIST_PERSISTENT, MAX_DOMAINS)
                .map_err(map)?;
            let raw = records
                .iter()
                .map(|(domain, params)| {
                    let uuid = &domain.uuid;
                    raw_domain(
                        domain,
                        params,
                        autostart.contains(uuid),
                        persistent.contains(uuid),
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            wire::domains(raw)
        })
    }

    fn domain(&self, uuid: DomainUuid) -> Result<DomainInfo, HvError> {
        self.with(|c| {
            let domain = c.lookup_domain(uuid.to_bytes()).map_err(map)?;
            let records = c
                .domain_stats(
                    std::slice::from_ref(&domain),
                    LIST_STATS,
                    EVERY_DOMAIN,
                    MAX_DOMAINS,
                )
                .map_err(map)?;
            let [(found, params)] = records.as_slice() else {
                return Err(HvError::Malformed("not one record for one domain"));
            };
            if found.uuid != domain.uuid {
                return Err(HvError::Malformed("the stats of another domain"));
            }
            let autostart = c.domain_autostart(&domain).map_err(map)?;
            let persistent = c.domain_persistent(&domain).map_err(map)?;
            raw_domain(&domain, params, autostart, persistent)?.into_info()
        })
    }

    fn domain_xml(&self, uuid: DomainUuid, kind: XmlKind) -> Result<DomainXml, HvError> {
        let flags = match kind {
            XmlKind::Inactive => flags::XML_INACTIVE,
            XmlKind::Live => 0,
        };
        self.with(|c| {
            let domain = c.lookup_domain(uuid.to_bytes()).map_err(map)?;
            DomainXml::new(&c.domain_xml(&domain, flags, MAX_XML_BYTES).map_err(map)?)
        })
    }

    fn domain_stats(&self) -> Result<Vec<DomainStats>, HvError> {
        self.with(|c| {
            let records = c
                .domain_stats(&[], COUNTER_STATS, flags::LIST_ACTIVE, MAX_DOMAINS)
                .map_err(map)?;
            let raw = records
                .iter()
                .map(|(domain, params)| raw_stats(domain, params))
                .collect::<Result<Vec<_>, _>>()?;
            wire::stats(raw)
        })
    }

    /// The domain is looked up again by the uuid that was verified, and what is done is done to
    /// the one that came back for it. A refusal of polkit is `Denied`; nothing is retried.
    fn apply(&self, verified: &Verified) -> Result<(), HvError> {
        self.with(|c| {
            let domain = c.lookup_domain(verified.uuid().to_bytes()).map_err(map)?;
            match verified.action() {
                Action::Start => c.start_domain(&domain),
                Action::Shutdown => c.shutdown_domain(&domain),
                Action::ForceOff => c.destroy_domain(&domain),
                Action::Reboot => c.reboot_domain(&domain),
                Action::Suspend => c.suspend_domain(&domain),
                Action::Resume => c.resume_domain(&domain),
                Action::Autostart(on) => c.set_autostart(&domain, on),
            }
            .map_err(map)
        })
    }

    /// Looks the machine up by its uuid and freezes it: the permission is `domain:fs_freeze`, and
    /// the client sends no mount points and no flags. An error that is not `NotRunning`, `NotFound`
    /// or a refusal may still have frozen the guest (`TimedOut` above all): the caller thaws.
    fn freeze_guest(&self, uuid: DomainUuid) -> Result<u32, HvError> {
        self.with(|c| {
            let domain = c.lookup_domain(uuid.to_bytes()).map_err(map_guest)?;
            c.freeze_domain(&domain).map_err(map_guest)
        })
    }

    fn thaw_guest(&self, uuid: DomainUuid) -> Result<u32, HvError> {
        self.with(|c| {
            let domain = c.lookup_domain(uuid.to_bytes()).map_err(map_guest)?;
            c.thaw_domain(&domain).map_err(map_guest)
        })
    }

    /// The console goes over a connection of its own, made for it: the stream would otherwise
    /// share the one call in flight of the main one. The machine is looked up by the uuid and the
    /// console asked for (polkit: `domain:open_device`); the connection is then given to the
    /// stream, which closes it when the console is dropped.
    fn open_console(&self, uuid: DomainUuid) -> Result<Console, HvError> {
        let mut own = self.connect()?;
        let domain = own.lookup_domain(uuid.to_bytes()).map_err(map)?;
        own.open_console(&domain).map_err(map)?;
        let (channel, serial) = own.into_parts();
        let (input, output) = console::split(channel.into_stream(), serial)
            .map_err(|error| HvError::failed(&error.to_string()))?;
        Ok(Console {
            input: Box::new(input),
            output: Box::new(output),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_read_only_one_is_on_the_read_only_socket_in_that_mode_and_the_others_are_not() {
        let read_only = RpcHypervisor::system_read_only();
        assert_eq!(
            read_only.target.socket,
            Path::new("/run/libvirt/libvirt-sock-ro")
        );
        assert!(matches!(read_only.target.mode, Mode::ReadOnly));
        assert_eq!(read_only.target.owner, 0);
        let system = RpcHypervisor::system();
        assert_eq!(system.target.socket, Path::new(SYSTEM_SOCKET));
        assert!(matches!(system.target.mode, Mode::ReadWrite));
        let private = RpcHypervisor::at(Path::new("/x"), 5, Which::Session, DEFAULT_BUDGET);
        assert!(matches!(private.target.mode, Mode::ReadWrite));
    }
}
