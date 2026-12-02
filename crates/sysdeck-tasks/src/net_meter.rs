//! The line of the meters about the network: how fast the busiest interfaces send and
//! receive now, and what all of them have moved since the machine started.

use ratatui::{
    style::Style,
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_core::host::InterfaceUsage;
use sysdeck_panel::{human_bytes, palette};

/// The loopback carries what the machine says to itself, not what it says to the network.
const LOOPBACK: &str = "lo";
/// More interfaces than this would not leave room for the rest of the line; a machine with
/// containers can have dozens.
const SHOWN: usize = 3;
/// Shown where there is no rate yet.
const MISSING: &str = "-";

/// The line, or none when no interface has moved anything.
pub fn line(interfaces: &[InterfaceUsage]) -> Option<Line<'static>> {
    let mut real: Vec<&InterfaceUsage> = interfaces
        .iter()
        .filter(|i| i.name != LOOPBACK && !i.is_unused())
        .collect();
    if real.is_empty() {
        return None;
    }
    let received: u64 = real.iter().map(|i| i.rx_bytes).sum();
    let sent: u64 = real.iter().map(|i| i.tx_bytes).sum();
    real.sort_by(|a, b| {
        let by_rate = b.rate().unwrap_or(0.0).total_cmp(&a.rate().unwrap_or(0.0));
        let by_total = (b.rx_bytes + b.tx_bytes).cmp(&(a.rx_bytes + a.tx_bytes));
        by_rate.then(by_total).then_with(|| a.name.cmp(&b.name))
    });
    let muted = Style::new().fg(palette::muted());
    let mut spans = vec![Span::styled(t!("net_meter.title").into_owned(), muted)];
    for interface in real.iter().take(SHOWN) {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(
            interface.name.clone(),
            Style::new().fg(palette::accent()),
        ));
        spans.push(Span::raw(format!(
            " ↓ {} ↑ {}",
            rate(interface.rx_rate),
            rate(interface.tx_rate)
        )));
    }
    spans.push(Span::styled(
        format!(
            "   {} ↓ {} ↑ {}",
            t!("net_meter.since_boot"),
            human_bytes(received),
            human_bytes(sent)
        ),
        muted,
    ));
    Some(Line::from(spans))
}

/// Bytes a second as bytes are told, or a dash where there is no rate yet.
fn rate(value: Option<f64>) -> String {
    value.map_or_else(
        || MISSING.to_owned(),
        |bytes| format!("{}/s", human_bytes(bytes.max(0.0).round() as u64)),
    )
}

#[cfg(test)]
mod tests;
