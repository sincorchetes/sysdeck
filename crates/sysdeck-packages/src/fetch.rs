//! Where the signing key of a repository comes from: a file, or an `https` address.
//!
//! **A documented exception to "everything goes through D-Bus and systemd"** (see AGENTS.md):
//! the address is asked only when the user sends the form, with a generic `User-Agent` and
//! nothing else, `https` only, redirects not followed, ten seconds at most, and the answer cut
//! at the size of a key. It runs unprivileged, in the panel.

use std::{fs, io::Read, os::unix::fs::OpenOptionsExt, time::Duration};

use sysdeck_core::repository::{Key, key::MAX_KEY};
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig},
};

const TIMEOUT: Duration = Duration::from_secs(10);

/// Whether `from` says where a key can be taken from.
pub fn is_source(from: &str) -> bool {
    from.starts_with("https://") || from.starts_with('/')
}

/// The key at `from`. It blocks, so it is called off the draw loop.
pub fn key(from: &str) -> Result<Key, String> {
    let bytes = if from.starts_with('/') {
        read(from)
    } else if from.starts_with("https://") {
        download(from, true)
    } else {
        Err("an https address or a full path is needed".to_owned())
    }?;
    Key::read(&bytes).map_err(|e| e.to_string())
}

/// A regular file, read no further than a key can be (one byte more shows it is too big).
fn read(path: &str) -> Result<Vec<u8>, String> {
    let said = |e: std::io::Error| e.to_string();
    let file = fs::OpenOptions::new()
        .read(true)
        // A pipe or a device must not block the panel.
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
        .open(path)
        .map_err(said)?;
    if !file.metadata().map_err(said)?.is_file() {
        return Err("not a regular file".to_owned());
    }
    bounded(file)
}

fn bounded(from: impl Read) -> Result<Vec<u8>, String> {
    let mut bytes = vec![];
    from.take(MAX_KEY as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn download(url: &str, https_only: bool) -> Result<Vec<u8>, String> {
    let agent: Agent = Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .max_redirects(0)
        .https_only(https_only)
        .user_agent("sysdeck")
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let mut answer = agent.get(url).call().map_err(|e| e.to_string())?;
    if answer.status() != 200 {
        return Err(format!(
            "the server answered {} (redirects are not followed)",
            answer.status().as_u16()
        ));
    }
    bounded(answer.body_mut().as_reader())
}

#[cfg(test)]
mod tests;
