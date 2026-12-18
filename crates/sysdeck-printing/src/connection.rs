//! The connection selector of the add dialog (`docs/design/printing.md`, "Connection selector").
//! The user fills fields; the program validates each one and builds the device URI, so no raw
//! URI is typed and nothing outside `ipp`, `ipps`, `socket` and `lpd` can be made.

use std::{fmt, net::IpAddr};

const MAX_HOST: usize = 253;
const MAX_LABEL: usize = 63;
const MAX_PATH: usize = 127;

/// Why a field was refused. The panel turns it into a translated message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Host,
    Port,
    Resource,
    Queue,
    Usb,
    Name,
}

/// A DNS name or an IP address, and nothing else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host(String);

impl Host {
    pub fn new(text: &str) -> Result<Self, Refused> {
        let unbracketed = text
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .unwrap_or(text);
        if let Ok(address) = unbracketed.parse::<IpAddr>() {
            return Ok(Self(match address {
                IpAddr::V4(v4) => v4.to_string(),
                IpAddr::V6(v6) => format!("[{v6}]"),
            }));
        }
        if is_dns_name(text) {
            Ok(Self(text.to_owned()))
        } else {
            Err(Refused::Host)
        }
    }
}

impl fmt::Display for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn is_dns_name(text: &str) -> bool {
    let label = |part: &str| {
        !part.is_empty()
            && part.len() <= MAX_LABEL
            && !part.starts_with('-')
            && !part.ends_with('-')
            && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    !text.is_empty() && text.len() <= MAX_HOST && text.split('.').all(label)
}

/// A TCP port, 1 to 65535.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Port(u16);

impl Port {
    pub fn new(text: &str) -> Result<Self, Refused> {
        match text.parse::<u16>() {
            Ok(port) if port != 0 && text.bytes().all(|b| b.is_ascii_digit()) => Ok(Self(port)),
            _ => Err(Refused::Port),
        }
    }
}

/// A queue (LPD) or resource (IPP): `[A-Za-z0-9_./-]`, at most 127 characters, no `..`.
fn path_part(text: &str, refused: Refused) -> Result<String, Refused> {
    let allowed = |b: u8| b.is_ascii_alphanumeric() || b"_./-".contains(&b);
    if text.is_empty() || text.len() > MAX_PATH || text.contains("..") || !text.bytes().all(allowed)
    {
        return Err(refused);
    }
    Ok(text.to_owned())
}

/// What the dialog asks for each manual type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `ipps`, the first choice.
    Ipps,
    Ipp,
    /// JetDirect, not encrypted and not authenticated.
    Socket,
    /// Not encrypted and not authenticated.
    Lpd,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Ipps, Self::Ipp, Self::Socket, Self::Lpd];

    pub fn default_port(self) -> u16 {
        match self {
            Self::Ipps | Self::Ipp => 631,
            Self::Socket => 9100,
            Self::Lpd => 515,
        }
    }

    /// Whether the dialog must say that the traffic is neither encrypted nor authenticated.
    pub fn is_plain(self) -> bool {
        matches!(self, Self::Socket | Self::Lpd)
    }
}

/// A device URI made from validated parts, ready to show in full and to hand to the helper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceUri(String);

impl DeviceUri {
    /// `resource` is the resource of IPP and the queue of LPD; a JetDirect socket has neither.
    pub fn build(kind: Kind, host: &str, port: &str, resource: &str) -> Result<Self, Refused> {
        let host = Host::new(host)?;
        let Port(port) = if port.is_empty() {
            Port(kind.default_port())
        } else {
            Port::new(port)?
        };
        let uri = match kind {
            Kind::Ipps | Kind::Ipp => {
                let resource = if resource.is_empty() {
                    "ipp/print".to_owned()
                } else {
                    path_part(resource.trim_start_matches('/'), Refused::Resource)?
                };
                let scheme = if kind == Kind::Ipps { "ipps" } else { "ipp" };
                format!("{scheme}://{host}:{port}/{resource}")
            }
            Kind::Socket => format!("socket://{host}:{port}"),
            Kind::Lpd => {
                let queue = path_part(resource, Refused::Queue)?;
                format!("lpd://{host}:{port}/{queue}")
            }
        };
        Ok(Self(uri))
    }

    /// A USB device, as cupsd names one: `usb://Make/Model?serial=SERIAL`. Each part is made of
    /// plain characters, so what the device says cannot add a path, a query or an escape.
    pub fn usb(make: &str, model: &str, serial: Option<&str>) -> Result<Self, Refused> {
        let words = |text: &str| {
            let plain = |b: u8| b.is_ascii_alphanumeric() || b" _.+-".contains(&b);
            let fits = !text.trim().is_empty() && text.len() <= MAX_LABEL && !text.contains("..");
            (fits && text.bytes().all(plain)).then(|| text.trim().replace(' ', "%20"))
        };
        let (make, model) = (
            words(make).ok_or(Refused::Usb)?,
            words(model).ok_or(Refused::Usb)?,
        );
        let mut uri = format!("usb://{make}/{model}");
        if let Some(serial) = serial {
            let plain = |b: u8| b.is_ascii_alphanumeric() || b"_.-".contains(&b);
            let fits = !serial.is_empty() && serial.len() <= MAX_LABEL;
            if !fits || !serial.bytes().all(plain) {
                return Err(Refused::Usb);
            }
            uri.push_str("?serial=");
            uri.push_str(serial);
        }
        Ok(Self(uri))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DeviceUri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests;
