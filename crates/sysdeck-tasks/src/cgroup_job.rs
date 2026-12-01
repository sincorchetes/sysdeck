//! The job that reads the tree of cgroups: every running unit that owns one, from the
//! systemd of the system and from the systemd of the user's own session.
//!
//! The system's systemd knows `system.slice`, `user.slice` and every service, but the
//! programs of the user's session live in units of the user's systemd (`app.slice`, the
//! scope of each application), which only the session bus reaches. Without it the tree
//! would end at `user@1000.service`.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use sysdeck_core::{
    dbus::ZbusSystemd,
    usage::{UnitSampler, UnitUsage},
};
use sysdeck_panel::{Job, Outbox};
use zbus::Connection;

use crate::{ID, Message};

/// How often the tree is refreshed.
pub const REFRESH: Duration = Duration::from_secs(3);

/// One reading of the tree.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CgroupReading {
    /// The units of both systemds, with their CPU use since the previous reading.
    pub units: Vec<UnitUsage>,
    /// Whether the user's own systemd was read. When not, the tree stops at the user's
    /// manager and says so.
    pub user_manager: bool,
}

/// The job that reads the tree on the system bus and the session bus every [`REFRESH`],
/// for as long as the UI lives.
pub fn cgroup_job() -> Job {
    Job::new(ID, |out| async move {
        match Connection::system().await {
            Ok(system) => {
                let session = Connection::session().await.ok();
                watch_cgroups(system, session, out, REFRESH).await;
            }
            Err(e) => {
                out.send(Message::Cgroups(Err(e.to_string()))).await;
            }
        }
    })
}

/// Reads now and then every `every`, sending each result to the panel.
///
/// A failed reading of the system's systemd is reported and the next one tries again. A
/// session systemd that cannot be read is not an error: its units are left out and the
/// reading says so. Returns when the UI is gone.
pub async fn watch_cgroups(
    system: Connection,
    session: Option<Connection>,
    out: Outbox,
    every: Duration,
) {
    let system = ZbusSystemd::new(system);
    let session = session.map(ZbusSystemd::new);
    let mut sampler = UnitSampler::default();
    loop {
        let result = read(&system, session.as_ref(), &mut sampler).await;
        if !out.send(Message::Cgroups(result)).await {
            return;
        }
        tokio::time::sleep(every).await;
    }
}

async fn read(
    system: &ZbusSystemd,
    session: Option<&ZbusSystemd>,
    sampler: &mut UnitSampler,
) -> Result<CgroupReading, String> {
    let system_units = system.cgroup_usage().await.map_err(|e| e.to_string())?;
    let user_units = match session {
        Some(session) => session.cgroup_usage().await.ok().map(of_the_user),
        None => None,
    };
    let user_manager = user_units.is_some();
    let mut units = merge(system_units, user_units.unwrap_or_default());
    sampler.fill(&mut units, Instant::now());
    Ok(CgroupReading {
        units,
        user_manager,
    })
}

/// Marks the units as the user's own systemd's, so that an action on one goes there.
fn of_the_user(units: Vec<UnitUsage>) -> Vec<UnitUsage> {
    units
        .into_iter()
        .map(|unit| UnitUsage { user: true, ..unit })
        .collect()
}

/// The units of both systemds, once per cgroup. The user's systemd has a `-.slice` of its
/// own that is the cgroup of `user@1000.service`, a unit of the system's systemd: the
/// system's goes first and wins.
pub(crate) fn merge(system: Vec<UnitUsage>, user: Vec<UnitUsage>) -> Vec<UnitUsage> {
    let mut seen = HashSet::new();
    system
        .into_iter()
        .chain(user)
        .filter(|unit| seen.insert(unit.cgroup.clone()))
        .collect()
}

#[cfg(test)]
mod tests;
