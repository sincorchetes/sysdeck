//! Firewall status, read from systemd over D-Bus.

use crate::dbus::{SystemdClient, UnitState};

const FIREWALLD_UNIT: &str = "firewalld.service";
const NFTABLES_UNIT: &str = "nftables.service";

/// The service that is enforcing the firewall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Firewalld,
    Nftables,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirewallStatus {
    pub firewalld: UnitState,
    pub nftables: UnitState,
}

impl FirewallStatus {
    /// firewalld wins when both run: it manages nftables rules itself.
    pub fn active_backend(&self) -> Option<Backend> {
        if self.firewalld.is_running() {
            Some(Backend::Firewalld)
        } else if self.nftables.is_running() {
            Some(Backend::Nftables)
        } else {
            None
        }
    }
}

/// Queries systemd for both firewall services.
pub async fn load(client: &impl SystemdClient) -> zbus::Result<FirewallStatus> {
    Ok(FirewallStatus {
        firewalld: client.unit_state(FIREWALLD_UNIT).await?,
        nftables: client.unit_state(NFTABLES_UNIT).await?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeSystemd(Vec<(&'static str, UnitState)>);

    impl SystemdClient for FakeSystemd {
        async fn unit_state(&self, unit: &str) -> zbus::Result<UnitState> {
            self.0
                .iter()
                .find(|(name, _)| *name == unit)
                .map(|(_, state)| state.clone())
                .ok_or_else(|| zbus::Error::Failure(format!("no such unit: {unit}")))
        }
    }

    fn status(firewalld: UnitState, nftables: UnitState) -> FirewallStatus {
        FirewallStatus {
            firewalld,
            nftables,
        }
    }

    #[test]
    fn firewalld_wins_when_both_run() {
        let s = status(UnitState::Active, UnitState::Active);
        assert_eq!(s.active_backend(), Some(Backend::Firewalld));
    }

    #[test]
    fn nftables_is_used_when_firewalld_is_down() {
        let s = status(UnitState::Inactive, UnitState::Active);
        assert_eq!(s.active_backend(), Some(Backend::Nftables));
    }

    #[test]
    fn no_backend_when_nothing_runs() {
        let s = status(UnitState::Failed, UnitState::Inactive);
        assert_eq!(s.active_backend(), None);
    }

    #[tokio::test]
    async fn load_reads_both_units() {
        let client = FakeSystemd(vec![
            (FIREWALLD_UNIT, UnitState::Inactive),
            (NFTABLES_UNIT, UnitState::Active),
        ]);
        let got = load(&client).await.unwrap();
        assert_eq!(got, status(UnitState::Inactive, UnitState::Active));
    }

    #[tokio::test]
    async fn load_propagates_client_errors() {
        let client = FakeSystemd(vec![(FIREWALLD_UNIT, UnitState::Active)]);
        assert!(load(&client).await.is_err());
    }
}
