//! Rootless-first discovery of accessible Podman and Docker Unix domain sockets.
//!
//! Order of preference:
//! 1. `$XDG_RUNTIME_DIR/podman/podman.sock` (`Podman`, rootless)
//! 2. `$XDG_RUNTIME_DIR/docker.sock` (`Docker`, rootless)
//! 3. `/run/podman/podman.sock` (`Podman`, system/rootful)
//! 4. `/run/docker.sock` (`Docker`, system/rootful)
//!
//! Only verified Unix sockets (`S_ISSOCK`, not symlinks) that the unprivileged TUI UID can actually
//! connect to are returned.

use std::{path::PathBuf, time::Duration};

use tokio::net::UnixStream;

use crate::{
    http::verify_unix_socket,
    model::{EngineEndpoint, EngineKind},
};

pub fn candidate_endpoints(xdg_runtime_dir: Option<&str>) -> Vec<EngineEndpoint> {
    let mut out = Vec::with_capacity(4);
    if let Some(dir) =
        xdg_runtime_dir.filter(|d| d.starts_with('/') && !d.chars().any(char::is_control))
    {
        let base = PathBuf::from(dir);
        out.push(EngineEndpoint {
            kind: EngineKind::Podman,
            socket: base.join("podman/podman.sock"),
            rootless_path: true,
        });
        out.push(EngineEndpoint {
            kind: EngineKind::Docker,
            socket: base.join("docker.sock"),
            rootless_path: true,
        });
    }
    out.push(EngineEndpoint {
        kind: EngineKind::Podman,
        socket: PathBuf::from("/run/podman/podman.sock"),
        rootless_path: false,
    });
    out.push(EngineEndpoint {
        kind: EngineKind::Docker,
        socket: PathBuf::from("/run/docker.sock"),
        rootless_path: false,
    });
    out
}

pub async fn discover_accessible(candidates: &[EngineEndpoint]) -> Vec<EngineEndpoint> {
    let mut accessible = Vec::new();
    for ep in candidates {
        if verify_unix_socket(&ep.socket).is_err() {
            continue;
        }
        let ok = tokio::time::timeout(Duration::from_millis(400), UnixStream::connect(&ep.socket))
            .await
            .is_ok_and(|res| res.is_ok());
        if ok {
            accessible.push(ep.clone());
        }
    }
    accessible
}
