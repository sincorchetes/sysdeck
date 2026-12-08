//! Declarative NixOS configuration (`virtualisation.podman` or `virtualisation.docker`) for `#`.

use sysdeck_core::nix::{Config, Value};

use crate::model::{EngineInfo, EngineKind};

pub fn config(declarative: bool, info: Option<&EngineInfo>) -> Option<String> {
    if !declarative {
        return None;
    }
    let mut cfg = Config::default();
    match info.map(|i| (i.endpoint.kind, i.is_rootless())) {
        Some((EngineKind::Docker, true)) => {
            cfg.comment("Enable rootless Docker daemon in user sessions.");
            cfg.set("virtualisation.docker.rootless.enable", Value::Bool(true));
            cfg.set(
                "virtualisation.docker.rootless.setSocketVariable",
                Value::Bool(true),
            );
        }
        Some((EngineKind::Docker, false)) => {
            cfg.comment("Enable the system Docker daemon (rootful: members of docker have root-equivalent access).");
            cfg.set("virtualisation.docker.enable", Value::Bool(true));
        }
        _ => {
            cfg.comment(
                "Enable Podman (rootless by default) with DNS resolution for container networks.",
            );
            cfg.set("virtualisation.podman.enable", Value::Bool(true));
            cfg.set(
                "virtualisation.podman.defaultNetwork.settings.dns_enabled",
                Value::Bool(true),
            );
        }
    }
    Some(cfg.render())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::model::EngineEndpoint;

    #[test]
    fn renders_podman_or_docker_options_only_on_declarative_systems() {
        assert_eq!(config(false, None), None);
        let podman = config(true, None).unwrap();
        assert!(podman.contains("virtualisation.podman.enable = true;"));

        let rootless_docker = EngineInfo {
            endpoint: EngineEndpoint {
                kind: EngineKind::Docker,
                socket: PathBuf::from("/run/user/1000/docker.sock"),
                rootless_path: true,
            },
            version: "27.4".into(),
            daemon_rootless: true,
            selinux: false,
        };
        let nix_rl = config(true, Some(&rootless_docker)).unwrap();
        assert!(nix_rl.contains("virtualisation.docker.rootless.enable = true;"));

        let rootful_docker = EngineInfo {
            endpoint: EngineEndpoint {
                kind: EngineKind::Docker,
                socket: PathBuf::from("/run/docker.sock"),
                rootless_path: false,
            },
            version: "27.4".into(),
            daemon_rootless: false,
            selinux: false,
        };
        let nix_rf = config(true, Some(&rootful_docker)).unwrap();
        assert!(nix_rf.contains("virtualisation.docker.enable = true;"));
    }
}
