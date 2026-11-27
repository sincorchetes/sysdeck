//! Text of the Firewall work area.

use rust_i18n::t;

use sysdeck_core::{
    dbus::UnitState,
    firewall::{Backend, FirewallStatus},
};

use crate::app::Load;

pub fn lines(state: &Load<FirewallStatus>) -> Vec<String> {
    match state {
        // The service status is requested at startup, so Idle is only a brief "not yet".
        Load::Idle | Load::Loading => vec![t!("firewall.loading").into_owned()],
        Load::Failed(e) => vec![t!("firewall.error", reason = e).into_owned()],
        Load::Ready(s) => {
            let mut out = vec![
                t!("firewall.backend", name = backend_label(s.active_backend())).into_owned(),
                String::new(),
            ];
            out.extend(s.services.iter().map(|(b, st)| service_line(*b, st)));
            out
        }
    }
}

fn service_line(backend: Backend, state: &UnitState) -> String {
    t!(
        "firewall.service",
        name = backend.name(),
        state = state_label(state)
    )
    .into_owned()
}

fn backend_label(backend: Option<Backend>) -> String {
    match backend {
        Some(b) => b.name().to_owned(),
        None => t!("firewall.no_backend").into_owned(),
    }
}

fn state_label(state: &UnitState) -> String {
    match state {
        UnitState::Active => t!("unit.active").into_owned(),
        UnitState::Reloading => t!("unit.reloading").into_owned(),
        UnitState::Inactive => t!("unit.inactive").into_owned(),
        UnitState::Failed => t!("unit.failed").into_owned(),
        UnitState::Activating => t!("unit.activating").into_owned(),
        UnitState::Deactivating => t!("unit.deactivating").into_owned(),
        UnitState::Maintenance => t!("unit.maintenance").into_owned(),
        UnitState::Other(raw) => raw.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(
        firewalld: UnitState,
        firewall: UnitState,
        nftables: UnitState,
    ) -> Load<FirewallStatus> {
        Load::Ready(FirewallStatus {
            services: vec![
                (Backend::Firewalld, firewalld),
                (Backend::FirewallService, firewall),
                (Backend::Nftables, nftables),
            ],
        })
    }

    #[test]
    fn loading_says_so() {
        assert_eq!(lines(&Load::Loading), ["Loading firewall status…"]);
    }

    #[test]
    fn failure_shows_the_reason() {
        assert_eq!(
            lines(&Load::Failed("no bus".into())),
            ["Could not read firewall status: no bus"]
        );
    }

    #[test]
    fn ready_shows_backend_and_every_service() {
        let got = lines(&ready(
            UnitState::Inactive,
            UnitState::Active,
            UnitState::Failed,
        ));
        assert_eq!(
            got,
            [
                "Active backend: firewall",
                "",
                "firewalld: inactive",
                "firewall: active",
                "nftables: failed"
            ]
        );
    }

    #[test]
    fn no_backend_is_reported() {
        let got = lines(&ready(
            UnitState::Inactive,
            UnitState::Inactive,
            UnitState::Failed,
        ));
        assert_eq!(got[0], "Active backend: none");
    }

    #[test]
    fn every_unit_state_has_a_label() {
        for (state, want) in [
            (UnitState::Active, "active"),
            (UnitState::Reloading, "reloading"),
            (UnitState::Inactive, "inactive"),
            (UnitState::Failed, "failed"),
            (UnitState::Activating, "activating"),
            (UnitState::Deactivating, "deactivating"),
            (UnitState::Maintenance, "maintenance"),
            (UnitState::Other("weird".into()), "weird"),
        ] {
            assert_eq!(state_label(&state), want);
        }
    }
}
