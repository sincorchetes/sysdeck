//! Reading an OpenVPN configuration (`.ovpn`) into a NetworkManager `vpn` profile.
//!
//! Only what the OpenVPN plugin of NetworkManager has a setting for is carried over; the rest
//! is left out and said. A setting that runs a program (`up`, `plugin`, `script-security`...)
//! refuses the file, and certificates and keys must be files the profile points to: a block
//! inside the file (`<ca>`) would need sysdeck to write key files, which it does not do.

use std::collections::HashMap;

use zbus::{OwnedVariant, Variant};

use super::{
    ImportError, Imported, MAX_FILE, MAX_LINES, name_from,
    wireguard::{is_host, number},
};
use crate::netconf::{self, IpConfig, Settings};

const SERVICE: &str = "org.freedesktop.NetworkManager.openvpn";
const MAX_REMOTES: usize = 8;
const MAX_IGNORED: usize = 16;
const MAX_PATH: usize = 1024;
const MAX_TEXT: usize = 64;
/// Directives that run programs or load code: the file is refused for having them.
const COMMANDS: [&str; 15] = [
    "up",
    "down",
    "route-up",
    "route-pre-down",
    "ipchange",
    "tls-verify",
    "client-connect",
    "client-disconnect",
    "learn-address",
    "auth-user-pass-verify",
    "plugin",
    "script-security",
    "up-restart",
    "management",
    "config",
];
/// Directives that change nothing a profile keeps: not worth reporting.
const HARMLESS: [&str; 13] = [
    "client",
    "nobind",
    "persist-key",
    "persist-tun",
    "verb",
    "mute",
    "pull",
    "resolv-retry",
    "float",
    "key-direction",
    "ping",
    "ping-restart",
    "explicit-exit-notify",
];

type Data = HashMap<String, String>;

fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().expect("an owned value")
}

/// Whether the text looks like an OpenVPN configuration.
pub fn looks_like_openvpn(text: &str) -> bool {
    text.lines().take(MAX_LINES).any(|line| {
        let mut words = line.split_whitespace();
        matches!(words.next(), Some("remote" | "client"))
    })
}

/// A path to a file the profile points to: absolute, plain and bounded.
fn path(value: &str, line: usize) -> Result<String, ImportError> {
    let plain = |c: char| !c.is_control() && c != '"' && c != '\'';
    if value.starts_with('/') && value.len() <= MAX_PATH && value.chars().all(plain) {
        Ok(value.to_owned())
    } else {
        Err(ImportError::Bad(line, "path"))
    }
}

fn word(value: &str, line: usize) -> Result<String, ImportError> {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':');
    if !value.is_empty() && value.len() <= MAX_TEXT && value.chars().all(plain) {
        Ok(value.to_owned())
    } else {
        Err(ImportError::Bad(line, "value"))
    }
}

#[derive(Default)]
struct Reading {
    data: Data,
    remotes: Vec<String>,
    port: Option<String>,
    tcp: bool,
    user_pass: bool,
    ignored: Vec<String>,
}

impl Reading {
    fn ignore(&mut self, key: &str) {
        let key: String = key
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .take(32)
            .collect();
        if self.ignored.len() < MAX_IGNORED && !key.is_empty() && !self.ignored.contains(&key) {
            self.ignored.push(key);
        }
    }

    fn remote(&mut self, args: &[&str], line: usize) -> Result<(), ImportError> {
        let host = args.first().ok_or(ImportError::Bad(line, "endpoint"))?;
        if !is_host(host) {
            return Err(ImportError::Bad(line, "endpoint"));
        }
        let port = match args.get(1) {
            Some(port) => number(port, 1..=65535).ok_or(ImportError::Bad(line, "port"))?,
            None => 1194,
        };
        if self.remotes.len() >= MAX_REMOTES {
            return Err(ImportError::TooMany("servers"));
        }
        self.remotes.push(format!("{host}:{port}"));
        if args.get(2).is_some_and(|p| p.starts_with("tcp")) {
            self.tcp = true;
        }
        Ok(())
    }

    fn directive(&mut self, key: &str, args: &[&str], line: usize) -> Result<(), ImportError> {
        let first = args.first().copied();
        let need = || first.ok_or(ImportError::Bad(line, "value"));
        match key {
            "remote" => return self.remote(args, line),
            "port" | "rport" => {
                let port = number(need()?, 1..=65535).ok_or(ImportError::Bad(line, "port"))?;
                self.port = Some(port.to_string());
            }
            "proto" => self.tcp = need()?.starts_with("tcp"),
            "dev" => {
                let kind = if need()?.starts_with("tap") {
                    "tap"
                } else {
                    "tun"
                };
                self.data.insert("dev-type".into(), kind.into());
            }
            "ca" | "cert" | "key" => {
                self.data.insert(key.into(), path(need()?, line)?);
            }
            "tls-auth" => {
                self.data.insert("ta".into(), path(need()?, line)?);
                if let Some(direction) = args.get(1) {
                    let direction =
                        number(direction, 0..=1).ok_or(ImportError::Bad(line, "number"))?;
                    self.data.insert("ta-dir".into(), direction.to_string());
                }
            }
            "tls-crypt" => {
                self.data.insert("tls-crypt".into(), path(need()?, line)?);
            }
            "cipher" | "auth" => {
                self.data.insert(key.into(), word(need()?, line)?);
            }
            "remote-cert-tls" => {
                self.data.insert(key.into(), word(need()?, line)?);
            }
            "reneg-sec" => {
                let seconds =
                    number(need()?, 0..=86400 * 7).ok_or(ImportError::Bad(line, "number"))?;
                self.data
                    .insert("reneg-seconds".into(), seconds.to_string());
            }
            "tun-mtu" => {
                let mtu = number(need()?, 576..=9000).ok_or(ImportError::Bad(line, "number"))?;
                self.data.insert("tunnel-mtu".into(), mtu.to_string());
            }
            "comp-lzo" => {
                self.data.insert("comp-lzo".into(), "yes".into());
            }
            "auth-user-pass" => self.user_pass = true,
            "secret" => return Err(ImportError::Unsupported("static key")),
            _ if HARMLESS.contains(&key) => {}
            _ => self.ignore(key),
        }
        Ok(())
    }
}

fn read(text: &str) -> Result<Reading, ImportError> {
    if text.len() > MAX_FILE || text.lines().count() > MAX_LINES {
        return Err(ImportError::TooLarge);
    }
    let mut reading = Reading::default();
    for (at, raw) in text.lines().enumerate() {
        let line = at + 1;
        let content = raw.trim();
        if content.is_empty() || content.starts_with(['#', ';']) {
            continue;
        }
        if content.starts_with('<') {
            return Err(ImportError::Unsupported("inline certificates"));
        }
        let words: Vec<&str> = content.split_whitespace().collect();
        let key = words[0].trim_start_matches('-').to_ascii_lowercase();
        if COMMANDS.contains(&key.as_str()) {
            return Err(ImportError::Forbidden(
                COMMANDS
                    .iter()
                    .find(|c| **c == key)
                    .copied()
                    .unwrap_or("command"),
            ));
        }
        reading.directive(&key, &words[1..], line)?;
    }
    Ok(reading)
}

/// The kind of login the file sets up, by what it has.
fn connection_type(reading: &Reading) -> Result<&'static str, ImportError> {
    let has = |key: &str| reading.data.contains_key(key);
    match (has("cert") && has("key"), reading.user_pass) {
        (true, true) => Ok("password-tls"),
        (true, false) => Ok("tls"),
        (false, true) if has("ca") => Ok("password"),
        (false, true) => Err(ImportError::Missing("ca")),
        (false, false) => Err(ImportError::Missing("cert")),
    }
}

pub fn parse(stem: &str, text: &str) -> Result<Imported, ImportError> {
    let mut reading = read(text)?;
    if reading.remotes.is_empty() {
        return Err(ImportError::Missing("remote"));
    }
    let kind = connection_type(&reading)?;
    let mut data = std::mem::take(&mut reading.data);
    data.insert("connection-type".into(), kind.into());
    let remote = reading.remotes.join(", ");
    data.insert("remote".into(), remote);
    if let Some(port) = reading.port.take() {
        data.insert("port".into(), port);
    }
    if reading.tcp {
        data.insert("proto-tcp".into(), "yes".into());
    }
    if reading.user_pass {
        // The password is asked for each time, which the secret agent answers.
        data.insert("password-flags".into(), "2".into());
    }
    let name = name_from(stem);
    let connection = HashMap::from([
        ("id".to_owned(), owned(name.clone())),
        ("type".to_owned(), owned("vpn".to_owned())),
        ("autoconnect".to_owned(), owned(false)),
    ]);
    let vpn = HashMap::from([
        ("service-type".to_owned(), owned(SERVICE.to_owned())),
        ("data".to_owned(), owned(data)),
    ]);
    let settings = Settings::from([
        ("connection".to_owned(), connection),
        ("vpn".to_owned(), vpn),
    ]);
    let settings =
        netconf::write_config(settings, &IpConfig::default()).map_err(|_| ImportError::Invalid)?;
    Ok(Imported {
        name,
        settings,
        ignored: reading.ignored,
    })
}

#[cfg(test)]
mod tests;
