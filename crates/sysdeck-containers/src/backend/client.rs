//! Unix-socket client implementing `Containers` over Docker / Podman Engine API (`v1.41`).
//!
//! Never exposes container creation, exec, or host bind-mounts, and re-verifies target state fresh
//! over the socket right before `DELETE` (`RemoveContainer` / `RemoveImage`).

use std::{
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use futures_util::future::BoxFuture;

use super::{
    Action, Containers, Trouble,
    discover::{candidate_endpoints, discover_accessible},
    parse::{parse_containers, parse_error_message, parse_images, parse_info},
};
use crate::{
    http::{MAX_JSON_BYTES, MAX_LOG_BYTES, logs::decode_logs, request},
    model::{EngineEndpoint, Snapshot, clean},
    safety::valid_hex_id,
};

const API: &str = "/v1.41";
const READ_TIMEOUT: Duration = Duration::from_secs(5);
const ACT_TIMEOUT: Duration = Duration::from_secs(15);

pub struct SocketClient {
    candidates: Option<Vec<EngineEndpoint>>,
    selected: AtomicUsize,
}

impl Default for SocketClient {
    fn default() -> Self {
        Self {
            candidates: None,
            selected: AtomicUsize::new(0),
        }
    }
}

impl SocketClient {
    pub fn with_candidates(endpoints: Vec<EngineEndpoint>) -> Self {
        Self {
            candidates: Some(endpoints),
            selected: AtomicUsize::new(0),
        }
    }

    async fn resolve(&self) -> Result<(Vec<EngineEndpoint>, usize), Trouble> {
        let cands = match &self.candidates {
            Some(list) => list.clone(),
            None => candidate_endpoints(std::env::var("XDG_RUNTIME_DIR").ok().as_deref()),
        };
        let engines = discover_accessible(&cands).await;
        if engines.is_empty() {
            return Err(Trouble::NoSocket);
        }
        let idx = self.selected.load(Ordering::Relaxed) % engines.len();
        Ok((engines, idx))
    }

    async fn call_empty(
        socket: &Path,
        method: &'static str,
        target: &str,
        allow_304: bool,
    ) -> Result<(), Trouble> {
        let (code, body) = request(socket, method, target, 64 * 1024, ACT_TIMEOUT)
            .await
            .map_err(|e| Trouble::Other(clean(&e)))?;
        if (200..300).contains(&code) || (allow_304 && code == 304) {
            Ok(())
        } else {
            Err(Trouble::Other(parse_error_message(code, &body)))
        }
    }

    async fn get_json(socket: &Path, target: &str) -> Result<Vec<u8>, Trouble> {
        let (code, body) = request(socket, "GET", target, MAX_JSON_BYTES, READ_TIMEOUT)
            .await
            .map_err(|e| Trouble::Other(clean(&e)))?;
        if (200..300).contains(&code) {
            Ok(body)
        } else {
            Err(Trouble::Other(parse_error_message(code, &body)))
        }
    }

    async fn read_snapshot_for(
        engines: Vec<EngineEndpoint>,
        active: usize,
    ) -> Result<Snapshot, Trouble> {
        let ep = engines[active].clone();
        let info_b = Self::get_json(&ep.socket, &format!("{API}/info"))
            .await
            .unwrap_or_default();
        let cnt_b = Self::get_json(&ep.socket, &format!("{API}/containers/json?all=1")).await?;
        let img_b = Self::get_json(&ep.socket, &format!("{API}/images/json"))
            .await
            .unwrap_or_else(|_| b"[]".to_vec());
        let containers = parse_containers(&cnt_b).map_err(|e| Trouble::Other(clean(&e)))?;
        let images = parse_images(&img_b).map_err(|e| Trouble::Other(clean(&e)))?;
        let info = parse_info(ep, &info_b);
        Ok(Snapshot {
            engines,
            active,
            info,
            containers,
            images,
        })
    }
}

impl Containers for SocketClient {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
        Box::pin(async move {
            let (engines, active) = self.resolve().await?;
            Self::read_snapshot_for(engines, active).await
        })
    }

    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(async move {
            if let Action::SwitchEngine(idx) = action {
                self.selected.store(idx, Ordering::Relaxed);
                return Ok(());
            }
            let (engines, active) = self.resolve().await?;
            let sock = engines[active].socket.clone();
            match action {
                Action::SwitchEngine(_) => Ok(()),
                Action::Start(id) => container_post(&sock, &id, "start", true).await,
                Action::Stop(id) => container_post(&sock, &id, "stop?t=10", true).await,
                Action::Restart(id) => container_post(&sock, &id, "restart?t=10", false).await,
                Action::Pause(id) => container_post(&sock, &id, "pause", false).await,
                Action::Unpause(id) => container_post(&sock, &id, "unpause", false).await,
                Action::RemoveContainer(pin) => {
                    if !valid_hex_id(&pin.id) {
                        return Err(Trouble::Other("refused invalid container ID".into()));
                    }
                    let fresh = Self::read_snapshot_for(engines, active).await?;
                    let live = fresh.container(&pin.id).ok_or_else(|| {
                        Trouble::Other("container disappeared before confirmation; aborted".into())
                    })?;
                    if !live.is_stopped() {
                        return Err(Trouble::Other(
                            "container started running before confirmation; aborted".into(),
                        ));
                    }
                    Self::call_empty(
                        &sock,
                        "DELETE",
                        &format!("{API}/containers/{}", pin.id),
                        false,
                    )
                    .await
                }
                Action::RemoveImage(pin) => {
                    if !valid_hex_id(&pin.id) {
                        return Err(Trouble::Other("refused invalid image ID".into()));
                    }
                    let fresh = Self::read_snapshot_for(engines, active).await?;
                    let live = fresh.image(&pin.id).ok_or_else(|| {
                        Trouble::Other("image disappeared before confirmation; aborted".into())
                    })?;
                    if fresh.image_used_by_any(live) {
                        return Err(Trouble::Other(
                            "image became referenced by a container before confirmation; aborted"
                                .into(),
                        ));
                    }
                    Self::call_empty(&sock, "DELETE", &format!("{API}/images/{}", pin.id), false)
                        .await
                }
            }
        })
    }

    fn logs(&self, id: String, _name: String) -> BoxFuture<'_, Result<Vec<String>, Trouble>> {
        Box::pin(async move {
            if !valid_hex_id(&id) {
                return Err(Trouble::Other("refused invalid container ID".into()));
            }
            let (engines, active) = self.resolve().await?;
            let sock = &engines[active].socket;
            let url = format!("{API}/containers/{id}/logs?stdout=1&stderr=1&tail=200");
            let (code, body) = request(sock, "GET", &url, MAX_LOG_BYTES, READ_TIMEOUT)
                .await
                .map_err(|e| Trouble::Other(clean(&e)))?;
            if (200..300).contains(&code) {
                Ok(decode_logs(&body))
            } else {
                Err(Trouble::Other(parse_error_message(code, &body)))
            }
        })
    }
}

async fn container_post(sock: &Path, id: &str, op: &str, allow_304: bool) -> Result<(), Trouble> {
    if !valid_hex_id(id) {
        return Err(Trouble::Other("refused invalid container ID".into()));
    }
    SocketClient::call_empty(
        sock,
        "POST",
        &format!("{API}/containers/{id}/{op}"),
        allow_304,
    )
    .await
}
