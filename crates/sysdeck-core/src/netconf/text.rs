//! Reading what the user types: addresses, name servers and routes.
//!
//! Input is bounded before it is looked at, and anything that is not exactly what was
//! asked for is an error, never a guess.

use std::net::Ipv4Addr;

use super::model::{Cidr, Route};

/// Longest text taken in one field, in bytes.
const MAX_INPUT: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    TooLong,
    /// Not an IPv4 address.
    Address,
    /// A missing or impossible prefix (it must be written, `192.168.1.5/24`).
    Prefix,
    /// A route that is not `10.1.0.0/16 via 192.168.1.254 [metric 100]`.
    Route,
}

pub fn parse_ip(text: &str) -> Result<Ipv4Addr, ParseError> {
    text.trim().parse().map_err(|_| ParseError::Address)
}

pub fn parse_cidr(text: &str) -> Result<Cidr, ParseError> {
    let (address, prefix) = text.trim().split_once('/').ok_or(ParseError::Prefix)?;
    let digits = !prefix.is_empty() && prefix.bytes().all(|b| b.is_ascii_digit());
    let prefix: u8 = digits
        .then(|| prefix.parse().ok())
        .flatten()
        .filter(|prefix| *prefix <= 32)
        .ok_or(ParseError::Prefix)?;
    Ok(Cidr {
        address: parse_ip(address)?,
        prefix,
    })
}

fn words(text: &str) -> Result<impl Iterator<Item = &str>, ParseError> {
    if text.len() > MAX_INPUT {
        return Err(ParseError::TooLong);
    }
    Ok(text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|word| !word.is_empty()))
}

/// Addresses separated by spaces or commas; nothing at all is an empty list.
pub fn parse_ips(text: &str) -> Result<Vec<Ipv4Addr>, ParseError> {
    words(text)?.map(parse_ip).collect()
}

/// Addresses with a prefix, separated by spaces or commas.
pub fn parse_addresses(text: &str) -> Result<Vec<Cidr>, ParseError> {
    words(text)?.map(parse_cidr).collect()
}

/// Routes separated by `;`, each `destination/prefix via next-hop [metric n]`.
pub fn parse_routes(text: &str) -> Result<Vec<Route>, ParseError> {
    if text.len() > MAX_INPUT {
        return Err(ParseError::TooLong);
    }
    text.split(';')
        .map(str::trim)
        .filter(|route| !route.is_empty())
        .map(parse_route)
        .collect()
}

fn parse_route(text: &str) -> Result<Route, ParseError> {
    let parts: Vec<&str> = text.split_whitespace().collect();
    let (destination, hop, metric) = match parts.as_slice() {
        [destination, "via", hop] => (destination, hop, None),
        [destination, "via", hop, "metric", metric] => (destination, hop, Some(metric)),
        _ => return Err(ParseError::Route),
    };
    let metric = metric
        .map(|metric| metric.parse::<u32>().map_err(|_| ParseError::Route))
        .transpose()?;
    Ok(Route {
        destination: parse_cidr(destination)?,
        next_hop: parse_ip(hop)?,
        metric,
    })
}

/// Addresses as the user types them, separated by commas.
pub fn format_addresses(addresses: &[Cidr]) -> String {
    join(addresses)
}

/// Name servers as the user types them, separated by commas.
pub fn format_ips(addresses: &[Ipv4Addr]) -> String {
    join(addresses)
}

/// Routes as the user types them, separated by `;`.
pub fn format_routes(routes: &[Route]) -> String {
    routes
        .iter()
        .map(|route| match route.metric {
            Some(metric) => format!(
                "{} via {} metric {metric}",
                route.destination, route.next_hop
            ),
            None => format!("{} via {}", route.destination, route.next_hop),
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn join(items: &[impl ToString]) -> String {
    items
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests;
