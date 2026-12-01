//! What is typed for one family (IPv4 or IPv6): the fields of a page of the form.

use sysdeck_core::netconf::{
    self, ConfigError, Family, IpSettings, Method, ParseError, format_addresses, format_ips,
    format_routes,
};

use super::Field;

/// Longest text taken in a field, in characters.
pub(crate) const MAX_TEXT: usize = 512;

/// Why what was typed in a page cannot be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PageIssue {
    Parse(Field, ParseError),
    Config(ConfigError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Page {
    pub(crate) method: Method,
    pub(crate) addresses: String,
    pub(crate) gateway: String,
    pub(crate) dns: String,
    pub(crate) routes: String,
    pub(crate) ignore_auto_dns: bool,
    pub(crate) never_default: bool,
}

impl Page {
    pub(crate) fn new<A: Family>(settings: &IpSettings<A>) -> Self {
        Self {
            method: settings.method,
            addresses: format_addresses(&settings.addresses),
            gateway: settings.gateway.map(|g| g.to_string()).unwrap_or_default(),
            dns: format_ips(&settings.dns),
            routes: format_routes(&settings.routes),
            ignore_auto_dns: settings.ignore_auto_dns,
            never_default: settings.never_default,
        }
    }

    /// The text of a field, for the ones that are typed.
    pub(crate) fn text(&self, field: Field) -> Option<&str> {
        match field {
            Field::Addresses => Some(&self.addresses),
            Field::Gateway => Some(&self.gateway),
            Field::Dns => Some(&self.dns),
            Field::Routes => Some(&self.routes),
            _ => None,
        }
    }

    pub(crate) fn text_mut(&mut self, field: Field) -> Option<&mut String> {
        match field {
            Field::Addresses => Some(&mut self.addresses),
            Field::Gateway => Some(&mut self.gateway),
            Field::Dns => Some(&mut self.dns),
            Field::Routes => Some(&mut self.routes),
            _ => None,
        }
    }

    /// Flips the switch of a field; `false` if it is not one.
    pub(crate) fn flip(&mut self, field: Field) -> bool {
        match field {
            Field::IgnoreAutoDns => self.ignore_auto_dns ^= true,
            Field::NeverDefault => self.never_default ^= true,
            _ => return false,
        }
        true
    }

    /// The method after (or before) this one among those the family has.
    pub(crate) fn cycle<A: Family>(&mut self, delta: isize) {
        let at = A::METHODS
            .iter()
            .position(|m| *m == self.method)
            .unwrap_or(0);
        let len = A::METHODS.len();
        let next = (at + len).saturating_add_signed(delta) % len;
        self.method = A::METHODS[next];
    }

    /// The settings the page stands for, checked.
    pub(crate) fn build<A: Family>(&self) -> Result<IpSettings<A>, PageIssue> {
        let gateway = match self.gateway.trim() {
            "" => None,
            text => Some(in_field(Field::Gateway, netconf::parse_ip(text))?),
        };
        let settings = IpSettings {
            method: self.method,
            addresses: in_field(Field::Addresses, netconf::parse_addresses(&self.addresses))?,
            gateway,
            dns: in_field(Field::Dns, netconf::parse_ips(&self.dns))?,
            ignore_auto_dns: self.ignore_auto_dns,
            routes: in_field(Field::Routes, netconf::parse_routes(&self.routes))?,
            never_default: self.never_default,
        };
        netconf::validate(&settings).map_err(PageIssue::Config)?;
        Ok(settings)
    }
}

/// A reading of what was typed in a field, with the field named if it failed.
fn in_field<T>(field: Field, result: Result<T, ParseError>) -> Result<T, PageIssue> {
    result.map_err(|error| PageIssue::Parse(field, error))
}
