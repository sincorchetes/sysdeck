//! What was found and is not a queue yet: USB printers and network ones, with the data a test
//! page will need. Nothing here can be added yet; it only says what is there.

use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::palette;

use super::{muted, row, title};
use crate::{
    discovery::{Entry, NetworkPrinter, ServiceKind, UsbPrinter},
    panel::{PrintingPanel, Section},
    text::{clean, fit},
};

/// The most rows of found printers shown; the rest scroll.
const MOST_ROWS: usize = 5;
const KIND_WIDTH: usize = 22;
const REST: usize = 200;

/// The height of the section with its title: nothing without discovery.
pub fn rows(panel: &PrintingPanel) -> u16 {
    if panel.discovery.is_none() {
        return 0;
    }
    let body = panel.discovered().len().clamp(1, MOST_ROWS);
    u16::try_from(body + 1).unwrap_or(1)
}

pub fn draw(panel: &mut PrintingPanel, frame: &mut Frame, head: Rect, body: Rect) {
    if panel.discovery.is_none() {
        return;
    }
    frame.render_widget(Paragraph::new(heading(panel)), head);
    let entries = panel.discovered();
    if entries.is_empty() {
        let key = if panel.found.is_none() {
            "found_looking"
        } else {
            "found_none"
        };
        frame.render_widget(Paragraph::new(muted(t!(key).into_owned())), body);
        return;
    }
    let focused = panel.section == Section::Found;
    let lines: Vec<_> = entries
        .iter()
        .enumerate()
        .map(|(place, entry)| row(line(entry), focused && place == panel.found_cursor))
        .collect();
    panel
        .found_scroll
        .reveal(panel.found_cursor, usize::from(body.height));
    panel.found_scroll.show(frame, body, lines);
}

/// The title, and a word when avahi is not there to ask.
fn heading(panel: &PrintingPanel) -> Line<'static> {
    let mut line = title(panel, Section::Found);
    let no_avahi = panel
        .found
        .as_ref()
        .is_some_and(|found| found.network.is_none());
    if no_avahi {
        line.push_span(Span::styled(
            format!(" · {}", t!("found_no_avahi")),
            Style::new().fg(palette::warn()),
        ));
    }
    line
}

fn line(entry: &Entry) -> Line<'static> {
    let (kind, text) = match entry {
        Entry::Usb(usb) => (t!("found_usb").into_owned(), usb_text(usb)),
        Entry::Network(network) => (kind(network.kind), network_text(network)),
    };
    Line::from(vec![
        Span::styled(
            fit(&format!("   {kind}"), KIND_WIDTH),
            Style::new().fg(palette::accent()),
        ),
        Span::styled(clean(&text, REST), Style::new().fg(palette::text())),
    ])
}

fn kind(kind: ServiceKind) -> String {
    match kind {
        ServiceKind::Ipp => t!("found_ipp"),
        ServiceKind::Ipps => t!("found_ipps"),
        ServiceKind::Lpd => t!("found_lpd"),
    }
    .into_owned()
}

/// Make and model, then the ids, the serial if there is one, the device file and the device id.
fn usb_text(usb: &UsbPrinter) -> String {
    let (make, model) = usb.make_and_model();
    let name = [make, model]
        .into_iter()
        .flatten()
        .map(|part| part.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    let mut parts = vec![
        name,
        format!("{:04x}:{:04x}", usb.vendor_id, usb.product_id),
    ];
    if let Some(serial) = &usb.serial {
        parts.push(t!("found_serial", serial = serial).into_owned());
    }
    parts.extend(usb.bus_path.clone());
    parts.extend(usb.device_id.as_ref().map(ToString::to_string));
    parts.retain(|part| !part.is_empty());
    parts.join(" · ")
}

/// The model (else the name of the service), where it answers, and what it says it can do.
fn network_text(network: &NetworkPrinter) -> String {
    let name = if network.model.is_empty() {
        network.service.to_string()
    } else {
        network.model.to_string()
    };
    let host = network
        .host
        .clone()
        .or_else(|| network.address.map(|address| address.to_string()))
        .unwrap_or_default();
    let resource = network.resource.as_deref().unwrap_or_default();
    let place = if host.is_empty() {
        String::new()
    } else {
        format!("{host}:{}/{resource}", network.port)
    };
    let mut parts = vec![name, place];
    parts.extend(network.address.map(|address| address.to_string()));
    parts.extend(
        network
            .driverless
            .then(|| t!("found_driverless").into_owned()),
    );
    parts.extend(
        network
            .color
            .filter(|color| *color)
            .map(|_| t!("found_color").into_owned()),
    );
    parts.extend(
        network
            .duplex
            .filter(|duplex| *duplex)
            .map(|_| t!("found_duplex").into_owned()),
    );
    parts.extend(Some(network.note.to_string()).filter(|note| !note.is_empty()));
    parts.retain(|part| !part.is_empty());
    parts.join(" · ")
}

#[cfg(test)]
mod tests;
