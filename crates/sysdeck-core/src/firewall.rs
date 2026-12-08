//! Firewall status, read from systemd over D-Bus.

use crate::dbus::{SystemdClient, UnitState};

/// A service that can enforce the firewall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Firewalld,
    Ufw,
    /// `firewall.service`, the NixOS firewall.
    FirewallService,
    Nftables,
}

impl Backend {
    /// Backends in priority order: the first running one is the active one.
    /// firewalld manages nftables itself, and the NixOS firewall may load
    /// nftables rules, so nftables comes last.
    pub const ALL: [Backend; 4] = [
        Backend::Firewalld,
        Backend::Ufw,
        Backend::FirewallService,
        Backend::Nftables,
    ];

    pub fn unit(self) -> &'static str {
        match self {
            Backend::Firewalld => "firewalld.service",
            Backend::Ufw => "ufw.service",
            Backend::FirewallService => "firewall.service",
            Backend::Nftables => "nftables.service",
        }
    }

    /// Short name shown to the user (the unit name without `.service`).
    pub fn name(self) -> &'static str {
        match self {
            Backend::Firewalld => "firewalld",
            Backend::Ufw => "ufw",
            Backend::FirewallService => "firewall",
            Backend::Nftables => "nftables",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirewallStatus {
    /// One entry per backend, in [`Backend::ALL`] order.
    pub services: Vec<(Backend, UnitState)>,
}

impl FirewallStatus {
    pub fn active_backend(&self) -> Option<Backend> {
        self.services
            .iter()
            .find(|(_, state)| state.is_running())
            .map(|(backend, _)| *backend)
    }
}

/// Queries systemd for every firewall backend.
pub async fn load(client: &impl SystemdClient) -> zbus::Result<FirewallStatus> {
    let mut services = Vec::with_capacity(Backend::ALL.len());
    for backend in Backend::ALL {
        services.push((backend, client.unit_state(backend.unit()).await?));
    }
    Ok(FirewallStatus { services })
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

    /// Status with the given state per backend, in `Backend::ALL` order.
    fn status(firewalld: UnitState, firewall: UnitState, nftables: UnitState) -> FirewallStatus {
        FirewallStatus {
            services: vec![
                (Backend::Firewalld, firewalld),
                (Backend::FirewallService, firewall),
                (Backend::Nftables, nftables),
            ],
        }
    }

    #[test]
    fn units_and_names_match_the_services() {
        let got: Vec<_> = Backend::ALL.iter().map(|b| (b.unit(), b.name())).collect();
        assert_eq!(
            got,
            [
                ("firewalld.service", "firewalld"),
                ("ufw.service", "ufw"),
                ("firewall.service", "firewall"),
                ("nftables.service", "nftables"),
            ]
        );
    }

    #[test]
    fn firewalld_wins_over_everything() {
        let s = status(UnitState::Active, UnitState::Active, UnitState::Active);
        assert_eq!(s.active_backend(), Some(Backend::Firewalld));
    }

    #[test]
    fn firewall_service_wins_over_nftables() {
        let s = status(UnitState::Inactive, UnitState::Active, UnitState::Active);
        assert_eq!(s.active_backend(), Some(Backend::FirewallService));
    }

    #[test]
    fn nftables_is_used_when_nothing_else_runs() {
        let s = status(UnitState::Inactive, UnitState::Failed, UnitState::Active);
        assert_eq!(s.active_backend(), Some(Backend::Nftables));
    }

    #[test]
    fn no_backend_when_nothing_runs() {
        let s = status(UnitState::Failed, UnitState::Inactive, UnitState::Inactive);
        assert_eq!(s.active_backend(), None);
    }

    #[tokio::test]
    async fn load_reads_every_unit_in_priority_order() {
        let client = FakeSystemd(vec![
            ("nftables.service", UnitState::Failed),
            ("firewall.service", UnitState::Active),
            ("firewalld.service", UnitState::Inactive),
            ("ufw.service", UnitState::Inactive),
        ]);
        let got = load(&client).await.unwrap();
        let mut want = status(UnitState::Inactive, UnitState::Active, UnitState::Failed);
        want.services.insert(1, (Backend::Ufw, UnitState::Inactive));
        assert_eq!(got, want);
    }

    #[tokio::test]
    async fn load_propagates_client_errors() {
        let client = FakeSystemd(vec![("firewalld.service", UnitState::Active)]);
        assert!(load(&client).await.is_err());
    }
}
