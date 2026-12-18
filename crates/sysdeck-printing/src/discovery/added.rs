//! What was found and is not a queue yet: the found printers whose address does not appear in the
//! device URI of a printer CUPS already has. It is a best-effort match on text (the names of
//! makes differ, a URI may be `dnssd://`), so a printer that is set up in a way not recognized
//! here is shown again as found; nothing depends on it but what the panel lists.

use sysdeck_ipp::Printer;

use super::model::{Found, NetworkPrinter, UsbPrinter};

/// One line of the list of what was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry<'a> {
    Usb(&'a UsbPrinter),
    Network(&'a NetworkPrinter),
}

impl Found {
    /// USB printers first, then the network ones, without those that a queue already uses.
    pub fn entries(&self, printers: &[Printer]) -> Vec<Entry<'_>> {
        let uris: Vec<String> = printers
            .iter()
            .filter_map(|printer| printer.device_uri.as_ref())
            .map(|uri| decoded(uri.as_str()))
            .collect();
        let usb = self
            .usb
            .iter()
            .filter(|found| !uris.iter().any(|uri| usb_in(uri, found)))
            .map(Entry::Usb);
        let network = self
            .network
            .iter()
            .flatten()
            .filter(|found| !uris.iter().any(|uri| network_in(uri, found)))
            .map(Entry::Network);
        usb.chain(network).collect()
    }
}

/// The URI in lowercase with its `%20` escapes read.
fn decoded(uri: &str) -> String {
    let mut parts = uri.split('%');
    let mut out: Vec<u8> = parts.next().unwrap_or_default().bytes().collect();
    for part in parts {
        let escaped = part
            .get(..2)
            .filter(|pair| pair.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match escaped {
            Some(byte) => {
                out.push(byte);
                out.extend(part[2..].bytes());
            }
            None => {
                out.push(b'%');
                out.extend(part.bytes());
            }
        }
    }
    String::from_utf8_lossy(&out).to_lowercase()
}

/// `usb://Make/Model?serial=...`: the make and the model, and the serial if both give one.
fn usb_in(uri: &str, found: &UsbPrinter) -> bool {
    let (make, model) = found.make_and_model();
    let (Some(make), Some(model)) = (make, model) else {
        return false;
    };
    let start = format!("usb://{}/{}", make.as_str(), model.as_str()).to_lowercase();
    if !uri.starts_with(&start) {
        return false;
    }
    match (&found.serial, uri.split_once("serial=")) {
        (Some(serial), Some((_, queue))) => {
            queue.split('&').next() == Some(&serial.as_str().to_lowercase())
        }
        _ => true,
    }
}

/// The host of the URI is the host or the address found, a `dnssd://` URI names the service, or
/// the `uuid=` of the URI is the one announced.
fn network_in(uri: &str, found: &NetworkPrinter) -> bool {
    let Some((_, rest)) = uri.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?']).next().unwrap_or_default();
    let host = host_of(authority);
    let named = found
        .host
        .as_ref()
        .is_some_and(|name| host == name.to_lowercase());
    let addressed = found
        .address
        .is_some_and(|address| host == address.to_string());
    let service = format!("{}.{}.", found.service.as_str(), found.kind.service_type());
    let announced = uri.starts_with("dnssd://") && host.starts_with(&service.to_lowercase());
    let identified = found.uuid.as_ref().is_some_and(|uuid| {
        uri.split(['?', '&'])
            .any(|part| part.strip_prefix("uuid=") == Some(uuid))
    });
    named || addressed || announced || identified
}

/// The host of `host:port`, `[v6]:port` or `host`.
fn host_of(authority: &str) -> String {
    let authority = authority.rsplit('@').next().unwrap_or_default();
    let host = match authority.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    };
    host.trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests;
