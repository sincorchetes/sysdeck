//! Client side of the `sysdeckd` D-Bus API.

use zbus::Connection;

use crate::{
    host::{priority::Nice, process::ProcessSnapshot, signal::Signal},
    netfilter::Rule,
    process_wire::SnapshotDto,
    wire::RuleDto,
};

// The literals must match `wire::{DAEMON_NAME, DAEMON_PATH, FIREWALL_INTERFACE}`:
// the proxy macro only accepts string literals.
#[zbus::proxy(
    interface = "org.sysdeck.Firewall1",
    default_service = "org.sysdeck.Daemon1",
    default_path = "/org/sysdeck/Daemon1"
)]
trait Firewall {
    fn list_rules(&self, interactive: bool) -> zbus::Result<Vec<RuleDto>>;
}

// Same as above: the literals must match `wire::PROCESSES_INTERFACE`.
#[zbus::proxy(
    interface = "org.sysdeck.Processes1",
    default_service = "org.sysdeck.Daemon1",
    default_path = "/org/sysdeck/Daemon1"
)]
trait Processes {
    fn list(&self, interactive: bool) -> zbus::Result<SnapshotDto>;
}

// Same as above: the literals must match `wire::{SIGNALS_NAME, SIGNALS_PATH,
// SIGNALS_INTERFACE}`. This one is another service, with its own bus name.
#[zbus::proxy(
    interface = "org.sysdeck.Signals1",
    default_service = "org.sysdeck.Signals1",
    default_path = "/org/sysdeck/Signals1"
)]
trait Signals {
    fn send(&self, pid: u32, start_ticks: u64, signal: &str, interactive: bool)
    -> zbus::Result<()>;
}

// Same as above: the literals must match `wire::{PRIORITY_NAME, PRIORITY_PATH,
// PRIORITY_INTERFACE}`. Another service again, with its own bus name.
#[zbus::proxy(
    interface = "org.sysdeck.Priority1",
    default_service = "org.sysdeck.Priority1",
    default_path = "/org/sysdeck/Priority1"
)]
trait Priority {
    fn set_nice(
        &self,
        pid: u32,
        start_ticks: u64,
        nice: i32,
        interactive: bool,
    ) -> zbus::Result<()>;
}

// Same as above: the literals must match `wire::{POWER_NAME, POWER_PATH, POWER_INTERFACE}`.
#[zbus::proxy(
    interface = "org.sysdeck.Power1",
    default_service = "org.sysdeck.Power1",
    default_path = "/org/sysdeck/Power1"
)]
trait Power {
    fn apply_profile(&self, profile: &str, interactive: bool) -> zbus::Result<()>;
    fn set_saving(&self, saving: &str, on: bool, interactive: bool) -> zbus::Result<()>;
    fn set_charge(&self, mode: &str, interactive: bool) -> zbus::Result<()>;
}

/// Asks the power service how the battery is to be charged (full, up to 80 %, or bypass).
pub async fn set_charge_mode(
    conn: &Connection,
    mode: crate::battery_charge::Mode,
    interactive: bool,
) -> zbus::Result<()> {
    PowerProxy::new(conn)
        .await?
        .set_charge(mode.key(), interactive)
        .await
}

/// Asks the power service to switch a saving on or off (USB autosuspend, SATA link power).
pub async fn set_power_saving(
    conn: &Connection,
    saving: crate::power_saving::Saving,
    on: bool,
    interactive: bool,
) -> zbus::Result<()> {
    PowerProxy::new(conn)
        .await?
        .set_saving(saving.key(), on, interactive)
        .await
}

/// Asks the power service to apply `profile` to the CPU and the platform. `interactive`
/// lets the service ask the user to authenticate.
pub async fn apply_power_profile(
    conn: &Connection,
    profile: crate::power_profile::Profile,
    interactive: bool,
) -> zbus::Result<()> {
    PowerProxy::new(conn)
        .await?
        .apply_profile(profile.key(), interactive)
        .await
}

// Same as above: the literals must match `wire::{FANS_NAME, FANS_PATH, FANS_INTERFACE}`.
#[zbus::proxy(
    interface = "org.sysdeck.Fans1",
    default_service = "org.sysdeck.Fans1",
    default_path = "/org/sysdeck/Fans1"
)]
trait Fans {
    fn set_speed(&self, fan: &str, percent: u32, interactive: bool) -> zbus::Result<()>;
    fn release(&self, fan: &str) -> zbus::Result<()>;
}

/// Asks the fan service to hold the fan called `fan` at `percent` for a while (it must be asked
/// again before the lease ends, or the chip takes the fan back). `interactive` lets the
/// service ask the user to authenticate.
pub async fn set_fan_speed(
    conn: &Connection,
    fan: &str,
    percent: u8,
    interactive: bool,
) -> zbus::Result<()> {
    FansProxy::new(conn)
        .await?
        .set_speed(fan, u32::from(percent), interactive)
        .await
}

/// Gives the fan back to the chip at once.
pub async fn release_fan(conn: &Connection, fan: &str) -> zbus::Result<()> {
    FansProxy::new(conn).await?.release(fan).await
}

// Same as above: the literals must match `wire::{GPU_NAME, GPU_PATH, GPU_INTERFACE}`.
#[zbus::proxy(
    interface = "org.sysdeck.Gpu1",
    default_service = "org.sysdeck.Gpu1",
    default_path = "/org/sysdeck/Gpu1"
)]
trait Gpu {
    fn set_power_cap(&self, card: &str, watts: u32, interactive: bool) -> zbus::Result<()>;
    fn reset_power_cap(&self, card: &str) -> zbus::Result<()>;
}

/// Asks the GPU service to limit the card at PCI address `card` to `watts`. `interactive` lets
/// the service ask the user to authenticate.
pub async fn set_gpu_power_cap(
    conn: &Connection,
    card: &str,
    watts: u32,
    interactive: bool,
) -> zbus::Result<()> {
    GpuProxy::new(conn)
        .await?
        .set_power_cap(card, watts, interactive)
        .await
}

/// Gives the card its default limit back.
pub async fn reset_gpu_power_cap(conn: &Connection, card: &str) -> zbus::Result<()> {
    GpuProxy::new(conn).await?.reset_power_cap(card).await
}

// The literals must match `wire::{REPOSITORIES_NAME, REPOSITORIES_PATH}`.
#[zbus::proxy(
    interface = "org.sysdeck.Repositories1",
    default_service = "org.sysdeck.Repositories1",
    default_path = "/org/sysdeck/Repositories1"
)]
trait Repositories {
    #[allow(clippy::too_many_arguments)]
    fn add_repository(
        &self,
        name: &str,
        url: &str,
        suite: &str,
        components: &[String],
        signed_metadata: bool,
        key: &[u8],
        interactive: bool,
    ) -> zbus::Result<()>;
    fn remove_repository(&self, name: &str, interactive: bool) -> zbus::Result<()>;
}

/// A repository to add, as the user gave it. The service checks all of it again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRepository {
    pub name: String,
    pub url: String,
    /// apt's, and empty with dnf.
    pub suite: String,
    pub components: Vec<String>,
    pub signed_metadata: bool,
    /// The signing key, armored or binary.
    pub key: Vec<u8>,
}

/// Asks for a repository to be added. `interactive` lets the service ask for the password.
pub async fn add_repository(
    conn: &Connection,
    new: &NewRepository,
    interactive: bool,
) -> zbus::Result<()> {
    RepositoriesProxy::new(conn)
        .await?
        .add_repository(
            &new.name,
            &new.url,
            &new.suite,
            &new.components,
            new.signed_metadata,
            &new.key,
            interactive,
        )
        .await
}

/// Asks for a repository that sysdeck added to be removed, with its key.
pub async fn remove_repository(
    conn: &Connection,
    name: &str,
    interactive: bool,
) -> zbus::Result<()> {
    RepositoriesProxy::new(conn)
        .await?
        .remove_repository(name, interactive)
        .await
}

/// Asks the priority service to give the process `pid` that started at `start_ticks` the
/// niceness `nice`, if it still is that process. `interactive` lets the service ask the
/// user to authenticate.
pub async fn set_priority(
    conn: &Connection,
    pid: u32,
    start_ticks: u64,
    nice: Nice,
    interactive: bool,
) -> zbus::Result<()> {
    PriorityProxy::new(conn)
        .await?
        .set_nice(pid, start_ticks, nice.value(), interactive)
        .await
}

/// Asks the signals service to send `signal` to the process `pid` that started at
/// `start_ticks`, if it still is that process. `interactive` lets the service ask the
/// user to authenticate.
pub async fn send_signal(
    conn: &Connection,
    pid: u32,
    start_ticks: u64,
    signal: Signal,
    interactive: bool,
) -> zbus::Result<()> {
    SignalsProxy::new(conn)
        .await?
        .send(pid, start_ticks, signal.name(), interactive)
        .await
}

/// Asks `sysdeckd` for every process of the machine. `interactive` lets the service ask
/// the user to authenticate; a periodic read passes `false`.
pub async fn fetch_processes(
    conn: &Connection,
    interactive: bool,
) -> zbus::Result<ProcessSnapshot> {
    let dto = ProcessesProxy::new(conn).await?.list(interactive).await?;
    Ok(dto.into())
}

/// Asks `sysdeckd` for the active firewall rules. `interactive` lets the service ask
/// the user to authenticate; a periodic read passes `false`.
pub async fn fetch_rules(conn: &Connection, interactive: bool) -> zbus::Result<Vec<Rule>> {
    FirewallProxy::new(conn)
        .await?
        .list_rules(interactive)
        .await?
        .into_iter()
        .map(|dto| Rule::try_from(dto).map_err(zbus::Error::Failure))
        .collect()
}
