//! Drawing the WiFi panel: the interface, the table of networks and a line below.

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
    model::{Connectivity, Interface, LinkState, Network, Security, Snapshot},
    nm::Failure,
    panel::WifiPanel,
};

const NAME: usize = 34;
const SECURITY: usize = 13;
const SAVED: usize = 8;
const SIGNAL: usize = 14;
const BAR_CELLS: u8 = 5;

pub fn draw(panel: &mut WifiPanel, frame: &mut Frame, area: Rect) {
    match &panel.status {
        Load::Idle | Load::Loading => say(frame, area, &t!("loading"), palette::muted()),
        Load::Failed(Failure::Unavailable) => say(frame, area, &t!("unavailable"), palette::warn()),
        Load::Failed(Failure::Other(error)) => {
            say(frame, area, &t!("failed", error = error), palette::bad());
        }
        Load::Ready(snapshot) if snapshot.interface.is_none() => {
            say(frame, area, &t!("no_interface"), palette::warn());
        }
        Load::Ready(_) => show(panel, frame, area),
    }
}

fn say(frame: &mut Frame, area: Rect, text: &str, color: Color) {
    let line = Line::styled(format!(" {text}"), Style::new().fg(color));
    frame.render_widget(Paragraph::new(line), area);
}

fn show(panel: &mut WifiPanel, frame: &mut Frame, area: Rect) {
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

/// The question of whether to forget a network, or why the last command did not work.
fn footer(panel: &WifiPanel) -> Option<Line<'static>> {
    if let Some(name) = &panel.forgetting {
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

/// The interface and what it is doing, whether the radio is on, and the column titles.
fn header(panel: &WifiPanel) -> Vec<Line<'static>> {
    let (Some(snapshot), Some(interface)) = (panel.snapshot(), panel.interface()) else {
        return vec![];
    };
    let (mark, word, color) = if snapshot.enabled {
        ("\u{25cf}", t!("power_on"), palette::good())
    } else {
        ("\u{25cb}", t!("power_off"), palette::muted())
    };
    let mut radio = vec![Span::styled(
        format!(" {mark} {word}"),
        Style::new().fg(color),
    )];
    radio.extend(status_spans(snapshot));
    if panel.pending > 0 {
        let working = format!("   {}", t!("working"));
        radio.push(Span::styled(working, Style::new().fg(palette::muted())));
    }
    radio.push(passwords_span(snapshot, panel.keep));
    vec![
        Line::styled(
            format!(" {}  {}", interface.name, state(interface)),
            Style::new()
                .fg(palette::text())
                .add_modifier(Modifier::BOLD),
        ),
        Line::from(radio),
        titles(),
    ]
}

/// Whether the internet is reachable, and whether this machine is sharing its connection.
fn status_spans(snapshot: &Snapshot) -> Vec<Span<'static>> {
    let (word, color) = match snapshot.connectivity {
        Connectivity::Unknown => (t!("internet_unknown"), palette::muted()),
        Connectivity::None => (t!("internet_none"), palette::bad()),
        Connectivity::Portal => (t!("internet_portal"), palette::warn()),
        Connectivity::Limited => (t!("internet_limited"), palette::warn()),
        Connectivity::Full => (t!("internet_full"), palette::good()),
    };
    let mut spans = vec![Span::styled(
        format!("   {}", t!("internet", state = word)),
        Style::new().fg(color),
    )];
    if snapshot.hotspot {
        let sharing = format!("   {}", t!("hotspot_on"));
        spans.push(Span::styled(sharing, Style::new().fg(palette::good())));
    }
    spans
}

/// Where a new password goes: to the keyring, or into the connection (and why, if the user
/// wanted the keyring and it is not open).
fn passwords_span(snapshot: &Snapshot, keep: bool) -> Span<'static> {
    let (words, color) = match (keep, snapshot.keyring_open) {
        (true, true) => (t!("passwords_keyring"), palette::good()),
        (_, false) => (t!("passwords_profile_closed"), palette::muted()),
        (false, true) => (t!("passwords_profile"), palette::muted()),
    };
    Span::styled(format!("   {words}"), Style::new().fg(color))
}

fn state(interface: &Interface) -> String {
    match interface.state {
        LinkState::Unavailable => t!("state_unavailable"),
        LinkState::Disconnected => t!("state_disconnected"),
        LinkState::Connecting => t!("state_connecting"),
        LinkState::Connected => t!("state_connected"),
    }
    .into_owned()
}

fn titles() -> Line<'static> {
    let text = format!(
        "    {}{}{}{}{}",
        fit(&t!("col_name"), NAME),
        fit(&t!("col_security"), SECURITY),
        fit(&t!("col_saved"), SAVED),
        fit(&t!("col_signal"), SIGNAL),
        t!("col_band"),
    );
    Line::styled(text, Style::new().fg(palette::muted()))
}

fn rows(panel: &WifiPanel) -> Vec<Line<'static>> {
    let Some(snapshot) = panel.snapshot() else {
        return vec![];
    };
    if snapshot.networks.is_empty() {
        let (text, color) = if snapshot.enabled {
            (t!("no_networks"), palette::muted())
        } else {
            (t!("radio_off"), palette::warn())
        };
        return vec![Line::styled(format!(" {text}"), Style::new().fg(color))];
    }
    let cursor = panel.cursor();
    snapshot
        .networks
        .iter()
        .enumerate()
        .map(|(at, network)| row(network, at == cursor))
        .collect()
}

fn row(network: &Network, under_cursor: bool) -> Line<'static> {
    let marker = if under_cursor { "\u{25b8}" } else { " " };
    let (dot, name_color) = if network.active {
        ("\u{25cf}", palette::good())
    } else {
        (" ", palette::text())
    };
    let line = Line::from(vec![
        Span::raw(format!("{marker}{dot} ")),
        Span::styled(fit(&network.ssid, NAME), Style::new().fg(name_color)),
        Span::raw(fit(&security(network.security), SECURITY)),
        Span::raw(fit(&saved(network), SAVED)),
        Span::styled(
            fit(&signal(network.strength), SIGNAL),
            Style::new().fg(signal_color(network.strength)),
        ),
        Span::styled(
            band(network.frequency_mhz),
            Style::new().fg(palette::muted()),
        ),
    ]);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

fn saved(network: &Network) -> String {
    if network.saved.is_some() {
        t!("saved_yes").into_owned()
    } else {
        t!("saved_no").into_owned()
    }
}

pub(crate) fn security(security: Security) -> String {
    match security {
        Security::Open => t!("security_open").into_owned(),
        Security::Wep => "WEP".into(),
        Security::Wpa => "WPA".into(),
        Security::Wpa2 => "WPA2".into(),
        Security::Wpa3 => "WPA3".into(),
        Security::Enterprise => t!("security_enterprise").into_owned(),
        Security::Wpa3Enterprise => t!("security_wpa3_enterprise").into_owned(),
        Security::Owe => "OWE".into(),
    }
}

/// A bar of five cells and the percentage.
fn signal(strength: u8) -> String {
    let filled = strength.div_ceil(100 / BAR_CELLS).min(BAR_CELLS);
    let bar: String = (0..BAR_CELLS)
        .map(|cell| {
            if cell < filled {
                '\u{2588}'
            } else {
                '\u{2591}'
            }
        })
        .collect();
    format!("{bar} {strength}%")
}

fn signal_color(strength: u8) -> Color {
    match strength {
        60.. => palette::good(),
        30..=59 => palette::warn(),
        _ => palette::bad(),
    }
}

/// The band a frequency belongs to, or a dash when it is none of the WiFi ones.
fn band(frequency_mhz: u32) -> &'static str {
    match frequency_mhz {
        2400..=2500 => "2.4 GHz",
        4900..=5899 => "5 GHz",
        5900..=7125 => "6 GHz",
        _ => "-",
    }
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
mod tests;

#[cfg(test)]
mod keyring_tests;
