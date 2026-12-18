//! The IP configuration of a NetworkManager profile (IPv4 and IPv6): what it is, what
//! makes it valid, how the user types it, and how it reads from and writes to
//! NetworkManager.
//!
//! It is shared by the network panels (WiFi, Ethernet) so the rules live in one place.
//! Nothing here draws or asks the user anything: the panels do, in their own words.

pub(crate) mod client;
mod delete;
mod family;
mod model;
mod text;
mod validate;
mod wire;

pub use client::{ClientError, read, save};
pub use delete::{DeleteError, delete, uuid_of};
pub use family::Family;
pub use model::{
    Cidr, IpConfig, IpSettings, Ipv4Settings, Ipv6Settings, MAX_ADDRESSES, MAX_DNS, MAX_ROUTES,
    Method, Route,
};
pub use text::{
    ParseError, format_addresses, format_ips, format_routes, parse_addresses, parse_cidr, parse_ip,
    parse_ips, parse_routes,
};
pub use validate::{ConfigError, Kind, validate};
pub use wire::{EditError, Settings, read_config, read_ip, write_config, write_ip};
