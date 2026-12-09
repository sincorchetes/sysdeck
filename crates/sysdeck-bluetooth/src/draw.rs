//! Drawing the Bluetooth panel: the adapter, the table of devices and a line below.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::{Load, palette};

use crate::{
    bluez::Failure,
    model::{Adapter, Device},
    panel::BluetoothPanel,
};

const NAME: usize = 30;
const ADDRESS: usize = 19;
const STATE: usize = 13;
const TRUSTED: usize = 9;
const BATTERY: usize = 9;
const NETWORK: usize = 9;

pub fn draw(panel: &mut BluetoothPanel, frame: &mut Frame, area: Rect) {
    match &panel.status {
        Load::Idle | Load::Loading => say(frame, area, &t!("loading"), palette::muted()),
        Load::Failed(Failure::Unavailable) => say(frame, area, &t!("unavailable"), palette::warn()),
        Load::Failed(Failure::Other(error)) => {
            say(frame, area, &t!("failed", error = error), palette::bad());
        }
        Load::Ready(snapshot) if snapshot.adapter.is_none() => {
            say(frame, area, &t!("no_adapter"), palette::warn());
        }
        Load::Ready(_) => show(panel, frame, area),
    }
}

fn say(frame: &mut Frame, area: Rect, text: &str, color: Color) {
    let line = Line::styled(format!(" {text}"), Style::new().fg(color));
    frame.render_widget(Paragraph::new(line), area);
}

fn show(panel: &mut BluetoothPanel, frame: &mut Frame, area: Rect) {
    let [head, list, foot] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(header(panel)), head);
    let lines = rows(panel);
    panel
        .scroll
        .reveal(panel.cursor(), usize::from(list.height));
    let count = lines.len();
    panel.scroll.show(frame, list, lines);
    sysdeck_panel::click::list(list, panel.scroll.offset(), count, panel.cursor());
    if let Some(line) = footer(panel) {
        frame.render_widget(Paragraph::new(line), foot);
    }
}

/// The adapter, whether it is on and scanning, and the titles of the columns.
fn header(panel: &BluetoothPanel) -> Vec<Line<'static>> {
    let Some(adapter) = panel.adapter() else {
        return vec![];
    };
    let name = format!(" {}  {}", adapter.alias, adapter.address);
    let mut status = vec![Span::raw(" ")];
    status.extend(power(adapter));
    if adapter.sharing {
        let sharing = format!("   {}", t!("sharing"));
        status.push(Span::styled(sharing, Style::new().fg(palette::good())));
    }
    if adapter.discovering {
        let scanning = format!("   {}", t!("scanning"));
        status.push(Span::styled(scanning, Style::new().fg(palette::accent())));
    }
    if panel.pending > 0 {
        let working = format!("   {}", t!("working"));
        status.push(Span::styled(working, Style::new().fg(palette::muted())));
    }
    vec![
        Line::styled(
            name,
            Style::new()
                .fg(palette::text())
                .add_modifier(Modifier::BOLD),
        ),
        Line::from(status),
        titles(),
    ]
}

fn power(adapter: &Adapter) -> Vec<Span<'static>> {
    let (mark, word, color) = if adapter.powered {
        ("\u{25cf}", t!("power_on"), palette::good())
    } else {
        ("\u{25cb}", t!("power_off"), palette::muted())
    };
    vec![Span::styled(
        format!("{mark} {word}"),
        Style::new().fg(color),
    )]
}

fn titles() -> Line<'static> {
    let text = format!(
        "  {}{}{}{}{}{}{}",
        fit(&t!("col_name"), NAME),
        fit(&t!("col_address"), ADDRESS),
        fit(&t!("col_state"), STATE),
        fit(&t!("col_trusted"), TRUSTED),
        fit(&t!("col_battery"), BATTERY),
        fit(&t!("col_network"), NETWORK),
        t!("col_signal"),
    );
    Line::styled(text, Style::new().fg(palette::muted()))
}

fn rows(panel: &BluetoothPanel) -> Vec<Line<'static>> {
    let Load::Ready(snapshot) = &panel.status else {
        return vec![];
    };
    if snapshot.devices.is_empty() {
        let (text, color) = match panel.adapter() {
            Some(adapter) if !adapter.powered => (t!("adapter_off"), palette::warn()),
            _ => (t!("no_devices"), palette::muted()),
        };
        return vec![Line::styled(format!(" {text}"), Style::new().fg(color))];
    }
    let cursor = panel.cursor();
    snapshot
        .devices
        .iter()
        .enumerate()
        .map(|(at, device)| row(device, at == cursor))
        .collect()
}

fn row(device: &Device, under_cursor: bool) -> Line<'static> {
    let marker = if under_cursor { "\u{25b8} " } else { "  " };
    let name_color = match (device.connected, device.paired) {
        (true, _) => palette::good(),
        (false, true) => palette::text(),
        (false, false) => palette::muted(),
    };
    let trusted = if device.trusted {
        t!("trusted_yes")
    } else {
        t!("trusted_no")
    };
    let battery = device
        .battery
        .map_or_else(|| "-".to_owned(), |percent| format!("{percent}%"));
    let signal = device
        .rssi
        .map_or_else(|| "-".to_owned(), |dbm| format!("{dbm} dBm"));
    let line = Line::from(vec![
        Span::raw(marker),
        Span::styled(fit(&device.alias, NAME), Style::new().fg(name_color)),
        Span::styled(
            fit(&device.address, ADDRESS),
            Style::new().fg(palette::muted()),
        ),
        Span::raw(fit(&state(device), STATE)),
        Span::raw(fit(&trusted, TRUSTED)),
        Span::raw(fit(&battery, BATTERY)),
        Span::raw(fit(&network(device), NETWORK)),
        Span::raw(signal),
    ]);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

/// Whether the device offers its network, and whether it is in use.
fn network(device: &Device) -> String {
    match device.network {
        None => "-".to_owned(),
        Some(false) => t!("network_offered").into_owned(),
        Some(true) => t!("network_in_use").into_owned(),
    }
}

fn state(device: &Device) -> String {
    if device.connected {
        t!("state_connected").into_owned()
    } else if device.paired {
        t!("state_paired").into_owned()
    } else {
        t!("state_new").into_owned()
    }
}

/// A failure of the last command, or the question of whether to forget a device.
fn footer(panel: &BluetoothPanel) -> Option<Line<'static>> {
    if panel.sharing_question {
        let question = t!("confirm_share");
        return Some(Line::styled(
            format!(" {question}"),
            Style::new().fg(palette::warn()),
        ));
    }
    if let Some(name) = panel.forgetting_name() {
        let question = t!("confirm_forget", name = name);
        return Some(Line::styled(
            format!(" {question}"),
            Style::new().fg(palette::warn()),
        ));
    }
    let notice = panel.notice.as_ref()?;
    Some(Line::styled(
        format!(" {notice}"),
        Style::new().fg(palette::bad()),
    ))
}

/// `text` cut or padded to `width` characters, with a `…` where it was cut.
fn fit(text: &str, width: usize) -> String {
    let length = text.chars().count();
    if length < width {
        format!("{text}{}", " ".repeat(width - length))
    } else {
        let kept: String = text.chars().take(width.saturating_sub(2)).collect();
        format!("{kept}\u{2026} ")
    }
}

#[cfg(test)]
mod network_tests;
#[cfg(test)]
mod tests;
