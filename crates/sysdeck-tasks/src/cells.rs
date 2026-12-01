//! The text of each cell of the table. Pure formatting, no drawing.

use rust_i18n::t;
use sysdeck_core::usage::UnitUsage;
use sysdeck_panel::{human_bytes, human_rate};

/// Shown where systemd does not account for a value, or there is none yet.
const MISSING: &str = "-";

/// The eight columns: service, CPU, memory, tasks, disk read, disk write, network in,
/// network out. The four last are how fast, not how much: what moves now.
pub type Cells = [String; 8];

pub fn percent(value: Option<f64>) -> String {
    value.map_or_else(|| MISSING.to_owned(), |p| format!("{p:.1}%"))
}

pub fn bytes(value: Option<u64>) -> String {
    value.map_or_else(|| MISSING.to_owned(), human_bytes)
}

pub fn count(value: Option<u64>) -> String {
    value.map_or_else(|| MISSING.to_owned(), |n| n.to_string())
}

/// Bytes a second, or a dash where there is no figure yet.
pub fn rate(value: Option<f64>) -> String {
    value.map_or_else(|| MISSING.to_owned(), human_rate)
}

/// The service name without the `.service` suffix every row has.
pub fn service_name(unit: &UnitUsage) -> &str {
    unit.name.strip_suffix(".service").unwrap_or(&unit.name)
}

pub fn row(unit: &UnitUsage) -> Cells {
    [
        service_name(unit).to_owned(),
        percent(unit.cpu_percent),
        bytes(unit.memory_bytes),
        count(unit.tasks),
        rate(unit.rates.io_read),
        rate(unit.rates.io_write),
        rate(unit.rates.net_in),
        rate(unit.rates.net_out),
    ]
}

pub fn header() -> Cells {
    [
        t!("col.name").into_owned(),
        t!("col.cpu").into_owned(),
        t!("col.memory").into_owned(),
        t!("col.tasks").into_owned(),
        t!("col.read").into_owned(),
        t!("col.write").into_owned(),
        t!("col.net_in").into_owned(),
        t!("col.net_out").into_owned(),
    ]
}

#[cfg(test)]
mod tests;
