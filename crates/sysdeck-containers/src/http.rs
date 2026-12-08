//! Minimal, hardened HTTP/1.1 client over local Unix domain sockets for Podman and Docker.
//!
//! Documented exception to "everything goes through D-Bus and systemd": neither Podman nor Docker
//! exposes a D-Bus interface. All traffic stays strictly over verified local `AF_UNIX` sockets
//! (`lstat` `S_ISSOCK`, never symlinks, never TCP), with fixed request paths and bounded reads.

use std::{os::unix::fs::FileTypeExt, path::Path, time::Duration};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
};

pub mod logs;

pub const MAX_HEADER_BYTES: usize = 16 * 1024;
pub const MAX_JSON_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_LOG_BYTES: usize = 256 * 1024;

/// Verifies `path` is an absolute path with no control characters pointing directly (`lstat`, not
/// following symlinks) to a Unix domain socket (`S_ISSOCK`).
pub fn verify_unix_socket(path: &Path) -> Result<(), String> {
    let text = path
        .to_str()
        .ok_or_else(|| "socket path is not valid UTF-8".to_owned())?;
    if !path.is_absolute() || text.len() > 256 || text.chars().any(char::is_control) {
        return Err("refused non-absolute or malformed socket path".into());
    }
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        return Err("refused symlinked container socket".into());
    }
    if !meta.file_type().is_socket() {
        return Err("path is not a Unix domain socket".into());
    }
    Ok(())
}

pub fn valid_request_target(target: &str) -> bool {
    target.starts_with('/')
        && target.len() <= 256
        && !target.contains("..")
        && !target
            .chars()
            .any(|c| c.is_control() || c.is_ascii_whitespace())
}

pub async fn request(
    socket: &Path,
    method: &'static str,
    target: &str,
    max_body: usize,
    timeout: Duration,
) -> Result<(u16, Vec<u8>), String> {
    verify_unix_socket(socket)?;
    if !matches!(method, "GET" | "POST" | "DELETE") || !valid_request_target(target) {
        return Err("refused malformed HTTP method or target".into());
    }
    tokio::time::timeout(timeout, exchange(socket, method, target, max_body))
        .await
        .map_err(|_| "container socket timed out".to_owned())?
}

async fn exchange(
    socket: &Path,
    method: &'static str,
    target: &str,
    max_body: usize,
) -> Result<(u16, Vec<u8>), String> {
    let mut stream = UnixStream::connect(socket)
        .await
        .map_err(|e| e.to_string())?;
    let req = format!(
        "{method} {target} HTTP/1.1\r\nHost: localhost\r\nAccept: application/json\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| e.to_string())?;

    let cap = MAX_HEADER_BYTES
        .saturating_add(max_body)
        .saturating_add(4096);
    let mut raw = Vec::new();
    (&mut stream)
        .take((cap + 1) as u64)
        .read_to_end(&mut raw)
        .await
        .map_err(|e| e.to_string())?;
    if raw.len() > cap {
        return Err(format!("container response exceeded {max_body} byte limit"));
    }
    parse_http_response(&raw, max_body)
}

pub fn parse_http_response(raw: &[u8], max_body: usize) -> Result<(u16, Vec<u8>), String> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response headers from socket".to_owned())?;
    if split > MAX_HEADER_BYTES {
        return Err("HTTP response headers exceeded 16 KiB limit".into());
    }
    let head = std::str::from_utf8(&raw[..split])
        .map_err(|_| "non-UTF-8 HTTP headers from container socket".to_owned())?;
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let code: u16 = status_line
        .split_ascii_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "invalid HTTP status code from socket".to_owned())?;

    let mut chunked = false;
    let mut content_len: Option<usize> = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let k = k.trim();
            let v = v.trim();
            if k.eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            } else if k.eq_ignore_ascii_case("content-length") {
                let n: usize = v
                    .parse()
                    .map_err(|_| "invalid Content-Length from socket".to_owned())?;
                if n > max_body {
                    return Err(format!("Content-Length {n} exceeds {max_body} limit"));
                }
                content_len = Some(n);
            }
        }
    }

    let body_raw = &raw[split + 4..];
    let body = if chunked {
        decode_chunked(body_raw, max_body)?
    } else if let Some(n) = content_len {
        if body_raw.len() < n {
            return Err("truncated HTTP body from container socket".into());
        }
        body_raw[..n].to_vec()
    } else {
        if body_raw.len() > max_body {
            return Err(format!("HTTP body exceeds {max_body} limit"));
        }
        body_raw.to_vec()
    };
    Ok((code, body))
}

fn decode_chunked(mut buf: &[u8], max_body: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let crlf = buf
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| "malformed chunk header".to_owned())?;
        let size_hex = std::str::from_utf8(&buf[..crlf])
            .map_err(|_| "non-UTF-8 chunk size".to_owned())?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size =
            usize::from_str_radix(size_hex, 16).map_err(|_| "invalid hex chunk size".to_owned())?;
        buf = &buf[crlf + 2..];
        if size == 0 {
            break;
        }
        if out.len().saturating_add(size) > max_body {
            return Err(format!("chunked response exceeds {max_body} limit"));
        }
        if buf.len() < size + 2 || &buf[size..size + 2] != b"\r\n" {
            return Err("truncated HTTP chunk".into());
        }
        out.extend_from_slice(&buf[..size]);
        buf = &buf[size + 2..];
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
