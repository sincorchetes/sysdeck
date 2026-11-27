//! Text of the Firewall work area.

use rust_i18n::t;

use crate::{
    app::Load,
    dbus::UnitState,
    firewall::{Backend, FirewallStatus},
};

pub fn lines(state: &Load<FirewallStatus>) -> Vec<String> {
    match state {
        Load::Loading => vec![t!("firewall.loading").into_owned()],
        Load::Failed(e) => vec![t!("firewall.error", reason = e).into_owned()],
        Load::Ready(s) => vec![
            t!("firewall.backend", name = backend_label(s.active_backend())).into_owned(),
            String::new(),
            service_line("firewalld", &s.firewalld),
            service_line("nftables", &s.nftables),
        ],
    }
}

fn service_line(name: &str, state: &UnitState) -> String {
    t!("firewall.service", name = name, state = state_label(state)).into_owned()
}

fn backend_label(backend: Option<Backend>) -> String {
    match backend {
        Some(Backend::Firewalld) => "firewalld".to_owned(),
        Some(Backend::Nftables) => "nftables".to_owned(),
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

    fn ready(firewalld: UnitState, nftables: UnitState) -> Load<FirewallStatus> {
        Load::Ready(FirewallStatus {
            firewalld,
            nftables,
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
    fn ready_shows_backend_and_both_services() {
        let got = lines(&ready(UnitState::Active, UnitState::Failed));
        assert_eq!(
            got,
            [
                "Active backend: firewalld",
                "",
                "firewalld: active",
                "nftables: failed"
            ]
        );
    }

    #[test]
    fn nftables_backend_is_named() {
        let got = lines(&ready(UnitState::Inactive, UnitState::Active));
        assert_eq!(got[0], "Active backend: nftables");
    }

    #[test]
    fn no_backend_is_reported() {
        let got = lines(&ready(UnitState::Inactive, UnitState::Failed));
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
