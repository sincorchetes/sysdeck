//! The data sheet of the printer that goes on the test page. Everything in it comes from cupsd
//! or from the printer behind it, so it is untrusted: each value goes through `sanitize` (no
//! control characters, no bidi or zero-width marks) before the PDF writer cuts it again.
//! A value the device does not give is "not reported", never a guess.

use rust_i18n::t;
use sysdeck_ipp::{Printer, PrinterState, sanitize, wire::Attribute, wire::Value};

use super::{
    pdf::{MAX_VALUE, Page},
    time::utc,
};

/// The attributes asked of the printer for the sheet, besides those of the list.
pub const ATTRIBUTES: [&str; 8] = [
    "document-format-supported",
    "print-color-mode-supported",
    "sides-supported",
    "media-supported",
    "media-default",
    "printer-resolution-supported",
    "printer-resolution-default",
    "printer-firmware-string-version",
];

/// A list in the sheet shows this many items and then "and N more".
const MOST_ITEMS: usize = 12;

pub struct Facts<'a> {
    pub printer: &'a Printer,
    pub is_default: bool,
    /// The answer of `Get-Printer-Attributes` for [`ATTRIBUTES`]; empty if it could not be read.
    pub extra: &'a [Attribute],
    /// Seconds since the epoch.
    pub when: i64,
    pub version: &'a str,
}

pub fn page(facts: &Facts) -> Page {
    let printer = facts.printer;
    let uri = printer.device_uri.as_ref().map(ToString::to_string);
    let (host, port, resource) = uri.as_deref().map_or((None, None, None), parts);
    let scheme = printer
        .device_uri
        .as_ref()
        .map(|uri| uri.scheme().to_uppercase());
    let state = match printer.state {
        PrinterState::Idle => t!("printer_idle"),
        PrinterState::Processing => t!("printer_processing"),
        PrinterState::Stopped => t!("printer_stopped"),
        PrinterState::Unknown(_) => t!("printer_unknown"),
    };
    let yes_no = if facts.is_default {
        t!("page_yes")
    } else {
        t!("page_no")
    };
    let lines = [
        (t!("page_printer"), Some(printer.name.to_string())),
        (t!("page_model"), known(printer.make_and_model.as_str())),
        (t!("page_state"), Some(state.into_owned())),
        (t!("page_default"), Some(yes_no.into_owned())),
        (t!("page_driver"), driver(printer.make_and_model.as_str())),
        (t!("page_connection"), scheme.clone()),
        (t!("page_time"), Some(utc(facts.when))),
        (t!("page_version"), Some(facts.version.to_owned())),
        (t!("page_uri"), uri.clone()),
        (t!("page_host"), host),
        (t!("page_port"), port),
        (t!("page_resource"), resource),
        (t!("page_protocol"), scheme),
        (
            t!("page_uuid"),
            printer.uuid.as_ref().and_then(|u| known(u.as_str())),
        ),
        (t!("page_info"), known(printer.info.as_str())),
        (t!("page_location"), known(printer.location.as_str())),
        (
            t!("page_firmware"),
            list(facts.extra, "printer-firmware-string-version"),
        ),
        (
            t!("page_formats"),
            list(facts.extra, "document-format-supported"),
        ),
        (
            t!("page_colors"),
            list(facts.extra, "print-color-mode-supported"),
        ),
        (t!("page_sides"), list(facts.extra, "sides-supported")),
        (t!("page_media"), list(facts.extra, "media-supported")),
        (t!("page_media_default"), list(facts.extra, "media-default")),
        (
            t!("page_resolution"),
            list(facts.extra, "printer-resolution-supported"),
        ),
        (
            t!("page_resolution_default"),
            list(facts.extra, "printer-resolution-default"),
        ),
    ];
    Page {
        title: t!("page_title").into_owned(),
        lines: lines
            .into_iter()
            .map(|(label, value)| {
                let value = value.unwrap_or_else(|| t!("page_not_reported").into_owned());
                (label.into_owned(), value)
            })
            .collect(),
    }
}

fn known(text: &str) -> Option<String> {
    let clean = sanitize(text, MAX_VALUE);
    (!clean.is_empty()).then_some(clean)
}

/// Only a model that says it is driverless is called so; the PPD name is not known from here.
fn driver(model: &str) -> Option<String> {
    let lower = model.to_lowercase();
    (lower.contains("everywhere") || lower.contains("driverless"))
        .then(|| t!("page_driverless").into_owned())
}

/// Host, port and resource of a URI without credentials (`Uri` took them out).
fn parts(uri: &str) -> (Option<String>, Option<String>, Option<String>) {
    let Some((_, after)) = uri.split_once("://") else {
        return (None, None, None);
    };
    let (authority, resource) = after.find('/').map_or((after, ""), |at| after.split_at(at));
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) && !port.is_empty() => {
            (host, Some(port))
        }
        _ => (authority, None),
    };
    (
        known(host.trim_matches(['[', ']'])),
        port.and_then(known),
        known(resource),
    )
}

/// The values of an attribute, joined, at most [`MOST_ITEMS`] of them.
fn list(attributes: &[Attribute], name: &str) -> Option<String> {
    let attribute = attributes.iter().find(|attribute| attribute.name == name)?;
    let items: Vec<String> = attribute.values.iter().filter_map(item).collect();
    if items.is_empty() {
        return None;
    }
    let mut shown: Vec<String> = items.iter().take(MOST_ITEMS).cloned().collect();
    if items.len() > MOST_ITEMS {
        shown.push(t!("page_more", n = items.len() - MOST_ITEMS).into_owned());
    }
    Some(shown.join(", "))
}

fn item(value: &Value) -> Option<String> {
    match value {
        Value::String(_, text) => known(text),
        Value::Resolution {
            cross_feed,
            feed,
            units,
        } => {
            let unit = if *units == 4 { "dpcm" } else { "dpi" };
            Some(format!("{cross_feed}x{feed} {unit}"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
