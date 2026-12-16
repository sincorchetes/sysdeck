//! What the options of the plugins we know are: the name each plugin keeps them under, what
//! to call them for the user and what values they take, so that a VPN is filled in with
//! labelled rows (a gateway, a protocol to choose, a switch) and not as `key = value`.
//!
//! What the plugin keeps that is not here stays as it is: [`merge`] only touches what the
//! rows show. Plugins without a schema are edited as the plain list.

use sysdeck_core::vpn_options::{Options, USER_NAME};

pub const YES: &str = "yes";
pub const NO: &str = "no";

/// What a row holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// One of these `(value, what the user reads)`; the first is what the plugin does when
    /// the option is not there.
    Choice(&'static [(&'static str, &'static str)]),
    /// `yes` or `no`; off when it is not there.
    Toggle,
}

/// An option of a plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    pub key: &'static str,
    /// The key of its label in the catalogs.
    pub label: &'static str,
    pub kind: Kind,
    /// A VPN without it cannot connect, so it is asked for before saving.
    pub required: bool,
}

const fn field(key: &'static str, label: &'static str, kind: Kind) -> Field {
    Field {
        key,
        label,
        kind,
        required: false,
    }
}

const fn required(key: &'static str, label: &'static str) -> Field {
    Field {
        key,
        label,
        kind: Kind::Text,
        required: true,
    }
}

const OPENVPN: &[Field] = &[
    field(
        "connection-type",
        "field_authentication",
        Kind::Choice(&[
            ("tls", "Certificates (TLS)"),
            ("password", "Password"),
            ("password-tls", "Password with certificates (TLS)"),
            ("static-key", "Static key"),
        ]),
    ),
    required("remote", "field_gateway"),
    field("port", "field_port", Kind::Text),
    field("proto-tcp", "field_tcp", Kind::Toggle),
    field(USER_NAME, "field_user", Kind::Text),
    field("ca", "field_ca", Kind::Text),
    field("cert", "field_user_cert", Kind::Text),
    field("key", "field_user_key", Kind::Text),
    field("ta", "field_tls_auth", Kind::Text),
    field("cipher", "field_cipher", Kind::Text),
    field("auth", "field_hmac", Kind::Text),
];

const OPENCONNECT: &[Field] = &[
    field(
        "protocol",
        "field_protocol",
        Kind::Choice(&[
            ("anyconnect", "Cisco AnyConnect"),
            ("nc", "Juniper Network Connect"),
            ("gp", "Palo Alto GlobalProtect"),
            ("pulse", "Pulse Connect Secure"),
            ("f5", "F5 BIG-IP"),
            ("fortinet", "Fortinet SSL VPN"),
            ("array", "Array Networks SSL VPN"),
        ]),
    ),
    required("gateway", "field_gateway"),
    field(USER_NAME, "field_user", Kind::Text),
    field("cacert", "field_ca", Kind::Text),
    field("usercert", "field_user_cert", Kind::Text),
    field("userkey", "field_user_key", Kind::Text),
    field("proxy", "field_proxy", Kind::Text),
    field("useragent", "field_user_agent", Kind::Text),
    field("csd_enable", "field_trojan", Kind::Toggle),
    field("csd_wrapper", "field_trojan_script", Kind::Text),
];

/// The rows for the plugin named `plugin` (the name its service ends in), if we know it.
pub fn fields(plugin: &str) -> Option<&'static [Field]> {
    match plugin {
        "openvpn" => Some(OPENVPN),
        "openconnect" => Some(OPENCONNECT),
        _ => None,
    }
}

fn value_of<'a>(options: &'a [(String, String)], key: &str) -> Option<&'a str> {
    options
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

/// The values a choice row offers: those of the schema, and the one the profile has when
/// the schema does not know it, so that saving never replaces it by another.
pub fn choices(field: &Field, options: &[(String, String)]) -> Vec<(String, String)> {
    let Kind::Choice(known) = field.kind else {
        return vec![];
    };
    let mut all: Vec<(String, String)> = known
        .iter()
        .map(|(value, label)| ((*value).to_owned(), (*label).to_owned()))
        .collect();
    if let Some(current) = value_of(options, field.key)
        && !all.iter().any(|(value, _)| value == current)
    {
        all.push((current.to_owned(), current.to_owned()));
    }
    all
}

/// Which of `choices` the profile has now.
pub fn chosen(field: &Field, options: &[(String, String)], choices: &[(String, String)]) -> usize {
    value_of(options, field.key)
        .and_then(|current| choices.iter().position(|(value, _)| value == current))
        .unwrap_or(0)
}

fn set(options: &mut Options, key: &str, value: &str) {
    match options.iter_mut().find(|(name, _)| name == key) {
        Some((_, old)) => value.clone_into(old),
        None => options.push((key.to_owned(), value.to_owned())),
    }
}

/// What a row holds when the user is done with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Text(String),
    /// The value chosen.
    Choice(String),
    Toggle(bool),
}

/// The options of the profile with the answers of the rows put in. What is the same as
/// when it is not there is not written, so a profile keeps the few options it had.
pub fn merge(fields: &[Field], original: &[(String, String)], answers: &[Answer]) -> Options {
    let mut options: Options = original.to_vec();
    for (field, answer) in fields.iter().zip(answers) {
        let present = value_of(&options, field.key).is_some();
        match answer {
            Answer::Text(text) if text.trim().is_empty() => {
                options.retain(|(name, _)| name != field.key);
            }
            Answer::Text(text) => set(&mut options, field.key, text.trim()),
            Answer::Choice(value) => {
                let default =
                    matches!(field.kind, Kind::Choice([(first, _), ..]) if first == value);
                if present || !default {
                    set(&mut options, field.key, value);
                }
            }
            Answer::Toggle(true) => set(&mut options, field.key, YES),
            Answer::Toggle(false) if present => set(&mut options, field.key, NO),
            Answer::Toggle(false) => {}
        }
    }
    options
}

#[cfg(test)]
mod tests;
