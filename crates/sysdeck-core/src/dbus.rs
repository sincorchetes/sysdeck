//! D-Bus access layer. Everything talks to systemd and friends over D-Bus:
//! no external APIs and no spawned processes.

pub use control::{UnitAction, UnitError, UnitKind};
use zbus::{Connection, OwnedObjectPath, proxy::CacheProperties};

pub mod blocking;
mod boot;
mod control;
pub mod owner;
mod security;
mod units;
mod usage;
mod watch;

/// `ActiveState` of a systemd unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitState {
    Active,
    Reloading,
    Inactive,
    Failed,
    Activating,
    Deactivating,
    Maintenance,
    /// A state this version does not know about.
    Other(String),
}

impl UnitState {
    pub fn parse(s: &str) -> Self {
        match s {
            "active" => Self::Active,
            "reloading" => Self::Reloading,
            "inactive" => Self::Inactive,
            "failed" => Self::Failed,
            "activating" => Self::Activating,
            "deactivating" => Self::Deactivating,
            "maintenance" => Self::Maintenance,
            other => Self::Other(other.to_owned()),
        }
    }

    /// True when the unit is running (or reloading its configuration).
    pub fn is_running(&self) -> bool {
        matches!(self, Self::Active | Self::Reloading)
    }
}

/// Read access to systemd. Panels depend on this trait, not on zbus,
/// so they can be tested with a fake.
pub trait SystemdClient {
    fn unit_state(&self, unit: &str) -> impl Future<Output = zbus::Result<UnitState>>;
}

/// One row of the Manager's `ListUnits` reply (only the fields sysdeck uses are named).
#[derive(Debug, serde::Deserialize, zbus::zvariant::Type)]
struct ListedUnit {
    name: String,
    _description: String,
    _load_state: String,
    active_state: String,
    _sub_state: String,
    _followed: String,
    path: OwnedObjectPath,
    _job_id: u32,
    _job_type: String,
    _job_path: OwnedObjectPath,
}

#[zbus::proxy(
    interface = "org.freedesktop.systemd1.Manager",
    default_service = "org.freedesktop.systemd1",
    default_path = "/org/freedesktop/systemd1"
)]
trait Manager {
    fn load_unit(&self, name: &str) -> zbus::Result<OwnedObjectPath>;

    fn list_units(&self) -> zbus::Result<Vec<ListedUnit>>;

    /// Asks systemd to emit unit change signals to this connection.
    fn subscribe(&self) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.systemd1.Unit",
    default_service = "org.freedesktop.systemd1"
)]
trait Unit {
    #[zbus(property)]
    fn active_state(&self) -> zbus::Result<String>;
}

/// [`SystemdClient`] backed by a D-Bus connection (system bus in production).
pub struct ZbusSystemd {
    conn: Connection,
    /// Whether the manager is the one of a user's session, which some settings of the audit of
    /// services do not apply to.
    user: bool,
}

impl ZbusSystemd {
    pub fn new(conn: Connection) -> Self {
        Self { conn, user: false }
    }

    /// The same over the connection to the manager of a user's session.
    pub fn new_user(conn: Connection) -> Self {
        Self { conn, user: true }
    }

    /// Connects to the system bus.
    pub async fn system() -> zbus::Result<Self> {
        Ok(Self::new(Connection::system().await?))
    }

    /// Connects to the session bus, where the systemd of the user's own session lives.
    /// Its units (`app.slice`, the scopes of the user's programs) are not on the system
    /// bus.
    pub async fn session() -> zbus::Result<Self> {
        Ok(Self::new_user(Connection::session().await?))
    }
}

impl SystemdClient for ZbusSystemd {
    async fn unit_state(&self, unit: &str) -> zbus::Result<UnitState> {
        // LoadUnit also works for units that are not loaded yet (reports "inactive").
        let path = ManagerProxy::new(&self.conn).await?.load_unit(unit).await?;
        let state = UnitProxy::builder(&self.conn)
            .path(path)
            .cache_properties(CacheProperties::No)
            .build()
            .await?
            .active_state()
            .await?;
        Ok(UnitState::parse(&state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_states() {
        for (raw, want) in [
            ("active", UnitState::Active),
            ("reloading", UnitState::Reloading),
            ("inactive", UnitState::Inactive),
            ("failed", UnitState::Failed),
            ("activating", UnitState::Activating),
            ("deactivating", UnitState::Deactivating),
            ("maintenance", UnitState::Maintenance),
        ] {
            assert_eq!(UnitState::parse(raw), want, "{raw}");
        }
    }

    #[test]
    fn unknown_state_is_preserved() {
        assert_eq!(UnitState::parse("weird"), UnitState::Other("weird".into()));
    }

    #[test]
    fn only_active_and_reloading_are_running() {
        assert!(UnitState::Active.is_running());
        assert!(UnitState::Reloading.is_running());
        assert!(!UnitState::Inactive.is_running());
        assert!(!UnitState::Failed.is_running());
        assert!(!UnitState::Activating.is_running());
        assert!(!UnitState::Other("x".into()).is_running());
    }
}
