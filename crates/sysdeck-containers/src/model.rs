//! Domain model for Podman and Docker sockets, containers, and local images. All strings, counts,
//! and log lines arriving from the Unix socket are untrusted and bounded.

use std::path::PathBuf;

pub const MAX_CONTAINERS: usize = 256;
pub const MAX_IMAGES: usize = 256;
pub const MAX_PORTS: usize = 16;
pub const MAX_MOUNTS: usize = 16;
pub const MAX_TAGS: usize = 8;
pub const MAX_TEXT: usize = 120;
pub const MAX_LOG_LINES: usize = 200;
pub const MAX_LINE_CHARS: usize = 240;

pub fn clean(text: &str) -> String {
    clean_bounded(text, MAX_TEXT)
}

pub fn clean_bounded(text: &str, max: usize) -> String {
    text.chars()
        .take(max)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineKind {
    Podman,
    Docker,
}

impl EngineKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Podman => "Podman",
            Self::Docker => "Docker",
        }
    }

    pub fn cli(self) -> &'static str {
        match self {
            Self::Podman => "podman",
            Self::Docker => "docker",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineEndpoint {
    pub kind: EngineKind,
    pub socket: PathBuf,
    pub rootless_path: bool,
}

impl EngineEndpoint {
    pub fn label(&self) -> String {
        let mode = if self.rootless_path {
            "rootless"
        } else {
            "system"
        };
        format!("{} ({mode})", self.kind.name())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineInfo {
    pub endpoint: EngineEndpoint,
    pub version: String,
    pub daemon_rootless: bool,
    pub selinux: bool,
}

impl EngineInfo {
    /// True only when running on a per-user `$XDG_RUNTIME_DIR` socket or explicitly reported
    /// rootless by the daemon (never true for `/run/docker.sock` unless Docker rootless reports it).
    pub fn is_rootless(&self) -> bool {
        self.endpoint.rootless_path || self.daemon_rootless
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainerState {
    Running,
    Paused,
    Exited,
    Created,
    Other(String),
}

impl ContainerState {
    pub fn from_raw(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "running" => Self::Running,
            "paused" => Self::Paused,
            "exited" | "stopped" => Self::Exited,
            "created" | "configured" => Self::Created,
            other => Self::Other(clean(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    pub command: String,
    pub state: ContainerState,
    pub status: String,
    pub ports: Vec<String>,
    pub mounts: Vec<String>,
    /// Bind mounts lacking `:Z` or `:z` relabeling options (causes `EACCES` on Fedora/AlmaLinux SELinux).
    pub unlabeled_binds: usize,
}

impl Container {
    pub fn short_id(&self) -> String {
        self.id.chars().take(12).collect()
    }

    pub fn display_name(&self) -> String {
        if self.name.is_empty() {
            self.short_id()
        } else {
            self.name.clone()
        }
    }

    pub fn is_running(&self) -> bool {
        self.state == ContainerState::Running
    }

    pub fn is_paused(&self) -> bool {
        self.state == ContainerState::Paused
    }

    pub fn is_stopped(&self) -> bool {
        !self.is_running() && !self.is_paused()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub id: String,
    pub repo_tags: Vec<String>,
    pub size: u64,
    pub containers: i64,
}

impl Image {
    pub fn short_id(&self) -> String {
        self.id.chars().take(12).collect()
    }

    pub fn primary_tag(&self) -> String {
        self.repo_tags
            .first()
            .filter(|t| !t.is_empty())
            .cloned()
            .unwrap_or_else(|| "<none>:<none>".into())
    }

    pub fn in_use(&self) -> bool {
        self.containers > 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub engines: Vec<EngineEndpoint>,
    pub active: usize,
    pub info: EngineInfo,
    pub containers: Vec<Container>,
    pub images: Vec<Image>,
}

impl Snapshot {
    pub fn container(&self, id: &str) -> Option<&Container> {
        self.containers.iter().find(|c| c.id == id)
    }

    pub fn image(&self, id: &str) -> Option<&Image> {
        self.images.iter().find(|i| i.id == id)
    }

    pub fn image_used_by_any(&self, img: &Image) -> bool {
        img.in_use()
            || self.containers.iter().any(|c| {
                c.image == img.id
                    || c.image.starts_with(&img.short_id())
                    || img.repo_tags.iter().any(|t| t == &c.image)
            })
    }
}

#[cfg(test)]
mod tests;
