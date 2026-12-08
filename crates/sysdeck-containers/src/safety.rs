//! Safety barriers, strict hex-ID validation, anti-TOCTOU pins, and safe shell command formatting
//! for Podman and Docker operations.

use crate::model::{Container, ContainerState, EngineKind, Image, Snapshot};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Denial {
    InvalidId,
    AlreadyRunning,
    NotRunning,
    RunningMustStopFirst,
    ImageInUse,
}

/// Pinned identity of a container or image captured when opening a destructive modal and re-checked
/// fresh against the daemon right before `DELETE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetPin {
    pub id: String,
    pub short_id: String,
    pub label: String,
}

impl TargetPin {
    pub fn of_container(c: &Container) -> Result<Self, Denial> {
        if !valid_hex_id(&c.id) {
            return Err(Denial::InvalidId);
        }
        Ok(Self {
            id: c.id.clone(),
            short_id: c.short_id(),
            label: c.display_name(),
        })
    }

    pub fn of_image(img: &Image) -> Result<Self, Denial> {
        if !valid_hex_id(&img.id) {
            return Err(Denial::InvalidId);
        }
        Ok(Self {
            id: img.id.clone(),
            short_id: img.short_id(),
            label: img.primary_tag(),
        })
    }
}

/// Container and image IDs must be 12..=64 hexadecimal digits (after stripping any `sha256:`
/// prefix), preventing URL path traversal, HTTP header injection, and shell metacharacters.
pub fn valid_hex_id(id: &str) -> bool {
    (12..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn check_start(c: &Container) -> Result<String, Denial> {
    if !valid_hex_id(&c.id) {
        return Err(Denial::InvalidId);
    }
    if c.is_running() {
        return Err(Denial::AlreadyRunning);
    }
    Ok(c.id.clone())
}

pub fn check_stop(c: &Container) -> Result<String, Denial> {
    if !valid_hex_id(&c.id) {
        return Err(Denial::InvalidId);
    }
    if c.is_stopped() {
        return Err(Denial::NotRunning);
    }
    Ok(c.id.clone())
}

pub fn check_restart(c: &Container) -> Result<String, Denial> {
    if !valid_hex_id(&c.id) {
        return Err(Denial::InvalidId);
    }
    Ok(c.id.clone())
}

pub fn check_pause_toggle(c: &Container) -> Result<(String, bool), Denial> {
    if !valid_hex_id(&c.id) {
        return Err(Denial::InvalidId);
    }
    match c.state {
        ContainerState::Running => Ok((c.id.clone(), true)),
        ContainerState::Paused => Ok((c.id.clone(), false)),
        _ => Err(Denial::NotRunning),
    }
}

pub fn check_remove_container(c: &Container) -> Result<TargetPin, Denial> {
    let pin = TargetPin::of_container(c)?;
    if !c.is_stopped() {
        return Err(Denial::RunningMustStopFirst);
    }
    Ok(pin)
}

pub fn check_remove_image(snap: &Snapshot, img: &Image) -> Result<TargetPin, Denial> {
    let pin = TargetPin::of_image(img)?;
    if snap.image_used_by_any(img) {
        return Err(Denial::ImageInUse);
    }
    Ok(pin)
}

/// Builds a shell-safe command (`podman exec -it <12-hex> /bin/sh`) to be typed into a new Terminal
/// tab without pressing Enter. Because `short_id` is verified to be 12 ASCII hex digits and `cli()`
/// is `"podman"` or `"docker"`, no shell metacharacters or control bytes can ever appear.
pub fn exec_shell_command(kind: EngineKind, c: &Container) -> Result<String, Denial> {
    if !valid_hex_id(&c.id) {
        return Err(Denial::InvalidId);
    }
    if !c.is_running() {
        return Err(Denial::NotRunning);
    }
    let short = c.short_id();
    debug_assert!(short.len() == 12 && short.chars().all(|ch| ch.is_ascii_hexdigit()));
    Ok(format!("{} exec -it {} /bin/sh", kind.cli(), short))
}

#[cfg(test)]
mod tests;
