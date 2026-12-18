//! Fetching LVFS metadata / `.cab` archives into sealed in-memory file descriptors (`memfd`) and
//! opening local `.cab` files with `O_NOFOLLOW`.
//!
//! **Documented exception to "everything goes through D-Bus and systemd"** (see AGENTS.md):
//! `org.freedesktop.fwupd` does not download HTTPS URLs itself; its `UpdateMetadata` and `Install`
//! methods accept open file descriptors and verify their JCAT / PKCS#7 signatures inside the
//! daemon. Downloads run unprivileged in the panel, only on a deliberate user action, strictly
//! `https://` against system TLS certificates (`PlatformVerifier`), with bounded sizes and
//! timeouts, and are sealed read-only in memory (`memfd_create` + `F_ADD_SEALS`) so no temporary
//! file touches `/tmp` and nothing can mutate the bytes while `fwupd` verifies and applies them.

use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    time::Duration,
};

use rustix::fs::{MemfdFlags, OFlags, SealFlags, fcntl_add_seals, memfd_create};
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig},
};

use crate::safety::{valid_cab_path, valid_https_url};

pub const MAX_METADATA: usize = 16 * 1024 * 1024;
pub const MAX_SIGNATURE: usize = 512 * 1024;
pub const MAX_CAB: usize = 128 * 1024 * 1024;

const META_TIMEOUT: Duration = Duration::from_secs(30);
const CAB_TIMEOUT: Duration = Duration::from_secs(120);

/// Wraps `bytes` in an anonymous, read-only sealed in-memory `File` rewound to offset 0.
pub fn sealed_memfd(bytes: &[u8]) -> Result<File, String> {
    let fd = memfd_create(
        c"sysdeck-fwupd",
        MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
    )
    .map_err(|e| e.to_string())?;
    let mut file = File::from(fd);
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    fcntl_add_seals(
        &file,
        SealFlags::WRITE | SealFlags::SHRINK | SealFlags::GROW | SealFlags::SEAL,
    )
    .map_err(|e| e.to_string())?;
    Ok(file)
}

/// Downloads an `https://` payload up to `max_bytes` and returns it as a sealed `memfd` `File`.
pub fn fetch_https_fd(url: &str, max_bytes: usize, timeout: Duration) -> Result<File, String> {
    if !valid_https_url(url) {
        return Err("refused non-HTTPS or malformed firmware URL".into());
    }
    let agent: Agent = Agent::config_builder()
        .timeout_global(Some(timeout))
        .max_redirects(3)
        .https_only(true)
        .user_agent("sysdeck")
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let mut resp = agent.get(url).call().map_err(|e| e.to_string())?;
    if resp.status() != 200 {
        return Err(format!("server answered HTTP {}", resp.status().as_u16()));
    }
    let bytes = read_bounded(resp.body_mut().as_reader(), max_bytes)?;
    if bytes.is_empty() {
        return Err("downloaded payload was empty".into());
    }
    sealed_memfd(&bytes)
}

pub fn fetch_metadata_pair(meta_url: &str, sig_url: &str) -> Result<(File, File), String> {
    let data = fetch_https_fd(meta_url, MAX_METADATA, META_TIMEOUT)?;
    let sig = fetch_https_fd(sig_url, MAX_SIGNATURE, META_TIMEOUT)?;
    Ok((data, sig))
}

pub fn fetch_remote_cab(cab_url: &str) -> Result<File, String> {
    fetch_https_fd(cab_url, MAX_CAB, CAB_TIMEOUT)
}

/// Opens a local `.cab` regular file without following symlinks, refusing world-writable, empty,
/// or oversized files, and returns its bytes as a sealed `memfd`.
pub fn open_local_cab(path: &str) -> Result<File, String> {
    if !valid_cab_path(path) {
        return Err("an absolute .cab file path is required".into());
    }
    let flags = (OFlags::NOFOLLOW | OFlags::NONBLOCK).bits().cast_signed();
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(flags)
        .open(path)
        .map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a regular file".into());
    }
    if meta.mode() & 0o002 != 0 {
        return Err("refused world-writable firmware archive".into());
    }
    if meta.len() == 0 {
        return Err("firmware archive is empty".into());
    }
    if meta.len() > MAX_CAB as u64 {
        return Err("firmware archive exceeds 128 MiB limit".into());
    }
    // The file stays the user's and writable, so fwupd is not handed the file itself: what it
    // verifies is what it applies, as with a download.
    let bytes = read_bounded(file, MAX_CAB)?;
    sealed_memfd(&bytes)
}

fn read_bounded(reader: impl Read, max_bytes: usize) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    reader
        .take(max_bytes as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    if buf.len() > max_bytes {
        return Err("downloaded payload exceeded maximum allowed size".into());
    }
    Ok(buf)
}

#[cfg(test)]
mod tests;
