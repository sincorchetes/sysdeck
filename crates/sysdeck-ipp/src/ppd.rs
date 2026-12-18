//! `CUPS-Get-PPDs`: the PPD files cupsd has installed (`docs/design/printing.md`, "Core scope").
//! Only the list is read; no file is fetched.

use crate::{
    client::Client,
    codes::operation,
    error::Error,
    limits::{MAX_PPDS, TEXT_WIDTH},
    sanitize::SafeText,
    types::Invalid,
    wire::{Attribute, Group, GroupKind, StringKind},
};

const MAX_PPD_NAME: usize = 255;
const PPD_ATTRIBUTES: [&str; 5] = [
    "ppd-name",
    "ppd-make",
    "ppd-make-and-model",
    "ppd-natural-language",
    "ppd-device-id",
];

/// The name of an installed PPD, as cupsd lists it (`everywhere`, `drv:///sample.drv/x.ppd`,
/// `lsb/usr/x.ppd.gz`): `[A-Za-z0-9_./:+,-]{1,255}` with no `..` component.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PpdName(String);

impl PpdName {
    pub fn new(name: &str) -> Result<Self, Invalid> {
        let allowed = |b: u8| b.is_ascii_alphanumeric() || b"_./:+,-".contains(&b);
        let traversal = name.split('/').any(|part| part == "..");
        if name.is_empty() || name.len() > MAX_PPD_NAME || traversal || !name.bytes().all(allowed) {
            return Err(Invalid("PPD name"));
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One installed PPD. Every text was sanitized.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ppd {
    pub name: PpdName,
    pub make: SafeText,
    pub make_and_model: SafeText,
    pub language: SafeText,
    /// The IEEE 1284 device id the PPD says it drives.
    pub device_id: SafeText,
}

impl Ppd {
    fn from_group(group: &Group) -> Option<Self> {
        let text = |name: &str| {
            group
                .attribute(name)
                .and_then(Attribute::first)
                .and_then(|value| value.as_str())
                .map_or_else(SafeText::default, |raw| SafeText::new(raw, TEXT_WIDTH))
        };
        let name = group
            .attribute("ppd-name")?
            .first()?
            .as_str()
            .and_then(|raw| PpdName::new(raw).ok())?;
        Some(Self {
            name,
            make: text("ppd-make"),
            make_and_model: text("ppd-make-and-model"),
            language: text("ppd-natural-language"),
            device_id: text("ppd-device-id"),
        })
    }
}

/// How the list of PPDs is narrowed, so the whole database is never pulled.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PpdQuery {
    /// Only this make, such as `HP` (`ppd-make`).
    pub make: Option<String>,
    /// Only PPDs that match this IEEE 1284 device id (`ppd-device-id`).
    pub device_id: Option<String>,
}

impl Client {
    /// `CUPS-Get-PPDs`, at most [`MAX_PPDS`] entries, narrowed by `query`.
    pub fn get_ppds(&self, query: &PpdQuery) -> Result<Vec<Ppd>, Error> {
        let mut attributes = vec![
            Attribute::integer("limit", i32::try_from(MAX_PPDS).unwrap_or(i32::MAX)),
            Attribute::keywords("requested-attributes", &PPD_ATTRIBUTES),
        ];
        for (name, value) in [
            ("ppd-make", &query.make),
            ("ppd-device-id", &query.device_id),
        ] {
            if let Some(value) = value {
                attributes.push(Attribute::string(
                    name,
                    StringKind::Text,
                    &crate::sanitize(value, TEXT_WIDTH),
                ));
            }
        }
        let answer = self.call("/", operation::CUPS_GET_PPDS, attributes, Vec::new())?;
        Ok(answer
            .groups_of(GroupKind::Printer)
            .filter_map(Ppd::from_group)
            .take(MAX_PPDS)
            .collect())
    }
}

#[cfg(test)]
mod tests;
