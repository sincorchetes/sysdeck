//! Bounded JSON parsers for Docker / Podman `/info`, `/containers/json?all=1`, `/images/json`,
//! and error replies.

use serde::Deserialize;

use crate::{
    model::{
        Container, ContainerState, EngineEndpoint, EngineInfo, Image, MAX_CONTAINERS, MAX_IMAGES,
        MAX_MOUNTS, MAX_PORTS, MAX_TAGS, clean,
    },
    safety::valid_hex_id,
};

#[derive(Default, Deserialize)]
struct RawHostSec {
    #[serde(default)]
    rootless: bool,
    #[serde(default, rename = "selinuxEnabled")]
    selinux_enabled: bool,
}

#[derive(Default, Deserialize)]
struct RawHost {
    #[serde(default, rename = "Security")]
    security: RawHostSec,
    #[serde(default)]
    security_lower: Option<RawHostSec>,
}

#[derive(Default, Deserialize)]
struct RawInfo {
    #[serde(default, rename = "ServerVersion")]
    server_version: String,
    #[serde(default, rename = "SecurityOptions")]
    security_options: Vec<String>,
    #[serde(default, rename = "Host")]
    host: RawHost,
}

#[derive(Default, Deserialize)]
struct RawPort {
    #[serde(default, rename = "IP")]
    ip: String,
    #[serde(default, rename = "PrivatePort")]
    private_port: u16,
    #[serde(default, rename = "PublicPort")]
    public_port: Option<u16>,
    #[serde(default, rename = "Type")]
    proto: String,
}

#[derive(Default, Deserialize)]
struct RawMount {
    #[serde(default, rename = "Type")]
    kind: String,
    #[serde(default, rename = "Source")]
    source: String,
    #[serde(default, rename = "Destination")]
    destination: String,
    #[serde(default, rename = "Mode")]
    mode: String,
    #[serde(default, rename = "RW")]
    rw: Option<bool>,
}

#[derive(Default, Deserialize)]
struct RawContainer {
    #[serde(default, rename = "Id")]
    id: String,
    #[serde(default, rename = "Names")]
    names: Vec<String>,
    #[serde(default, rename = "Image")]
    image: String,
    #[serde(default, rename = "Command")]
    command: String,
    #[serde(default, rename = "State")]
    state: String,
    #[serde(default, rename = "Status")]
    status: String,
    #[serde(default, rename = "Ports")]
    ports: Vec<RawPort>,
    #[serde(default, rename = "Mounts")]
    mounts: Vec<RawMount>,
}

#[derive(Default, Deserialize)]
struct RawImage {
    #[serde(default, rename = "Id")]
    id: String,
    #[serde(default, rename = "RepoTags")]
    repo_tags: Option<Vec<String>>,
    #[serde(default, rename = "Size")]
    size: i64,
    #[serde(default, rename = "Containers")]
    containers: i64,
}

#[derive(Default, Deserialize)]
struct RawError {
    #[serde(default)]
    message: String,
}

pub fn parse_info(endpoint: EngineEndpoint, bytes: &[u8]) -> EngineInfo {
    let raw: RawInfo = serde_json::from_slice(bytes).unwrap_or_default();
    let opt_has = |needle: &str| {
        raw.security_options
            .iter()
            .any(|s| s.to_ascii_lowercase().contains(needle))
    };
    let podman_rootless =
        raw.host.security.rootless || raw.host.security_lower.as_ref().is_some_and(|s| s.rootless);
    let podman_selinux = raw.host.security.selinux_enabled
        || raw
            .host
            .security_lower
            .as_ref()
            .is_some_and(|s| s.selinux_enabled);
    EngineInfo {
        endpoint,
        version: clean(&raw.server_version),
        daemon_rootless: opt_has("rootless") || podman_rootless,
        selinux: opt_has("selinux") || podman_selinux,
    }
}

pub fn parse_containers(bytes: &[u8]) -> Result<Vec<Container>, String> {
    let raw: Vec<RawContainer> =
        serde_json::from_slice(bytes).map_err(|e| format!("invalid containers JSON: {e}"))?;
    let mut out = Vec::with_capacity(raw.len().min(MAX_CONTAINERS));
    for r in raw.into_iter().take(MAX_CONTAINERS) {
        let id = r.id.trim().to_ascii_lowercase();
        if !valid_hex_id(&id) {
            continue;
        }
        let name = r
            .names
            .first()
            .map(|n| clean(n.trim_start_matches('/')))
            .unwrap_or_default();
        let ports = r
            .ports
            .into_iter()
            .take(MAX_PORTS)
            .filter(|p| p.private_port > 0)
            .map(|p| {
                let proto = if p.proto.is_empty() {
                    "tcp".into()
                } else {
                    clean(&p.proto)
                };
                match (p.ip.is_empty(), p.public_port) {
                    (false, Some(pub_p)) => {
                        format!("{}:{pub_p}->{}/{proto}", clean(&p.ip), p.private_port)
                    }
                    (true, Some(pub_p)) => format!("{pub_p}->{}/{proto}", p.private_port),
                    _ => format!("{}/{proto}", p.private_port),
                }
            })
            .collect();
        let mut unlabeled_binds = 0_usize;
        let mounts = r
            .mounts
            .into_iter()
            .take(MAX_MOUNTS)
            .filter(|m| !m.destination.is_empty())
            .map(|m| {
                let rw = if m.rw.unwrap_or(true) { "rw" } else { "ro" };
                let mode = format_mount_mode(rw, &m.mode);
                if m.kind.eq_ignore_ascii_case("bind") && !has_selinux_relabel(&m.mode) {
                    unlabeled_binds += 1;
                }
                format!("{}:{}:{mode}", clean(&m.source), clean(&m.destination))
            })
            .collect();
        out.push(Container {
            id,
            name,
            image: clean(&r.image),
            command: clean(&r.command),
            state: ContainerState::from_raw(&r.state),
            status: clean(&r.status),
            ports,
            mounts,
            unlabeled_binds,
        });
    }
    Ok(out)
}

pub fn parse_images(bytes: &[u8]) -> Result<Vec<Image>, String> {
    let raw: Vec<RawImage> =
        serde_json::from_slice(bytes).map_err(|e| format!("invalid images JSON: {e}"))?;
    let mut out = Vec::with_capacity(raw.len().min(MAX_IMAGES));
    for r in raw.into_iter().take(MAX_IMAGES) {
        let trimmed =
            r.id.trim()
                .trim_start_matches("sha256:")
                .to_ascii_lowercase();
        if !valid_hex_id(&trimmed) {
            continue;
        }
        let repo_tags = r
            .repo_tags
            .unwrap_or_default()
            .into_iter()
            .take(MAX_TAGS)
            .filter(|t| t != "<none>:<none>")
            .map(|t| clean(&t))
            .collect();
        out.push(Image {
            id: trimmed,
            repo_tags,
            size: u64::try_from(r.size.max(0)).unwrap_or(0),
            containers: r.containers,
        });
    }
    Ok(out)
}

pub fn parse_error_message(code: u16, bytes: &[u8]) -> String {
    if let Ok(err) = serde_json::from_slice::<RawError>(bytes)
        && !err.message.trim().is_empty()
    {
        return clean(err.message.trim());
    }
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        format!("HTTP {code}")
    } else {
        clean(trimmed)
    }
}

fn has_selinux_relabel(mode: &str) -> bool {
    mode.split(',').any(|tok| matches!(tok.trim(), "z" | "Z"))
}

fn format_mount_mode(rw: &str, raw_mode: &str) -> String {
    let trimmed = raw_mode.trim();
    if trimmed.is_empty() {
        return rw.to_owned();
    }
    let has_rw = trimmed
        .split(',')
        .any(|tok| matches!(tok.trim(), "rw" | "ro"));
    if has_rw {
        clean(trimmed)
    } else {
        format!("{rw},{}", clean(trimmed))
    }
}
