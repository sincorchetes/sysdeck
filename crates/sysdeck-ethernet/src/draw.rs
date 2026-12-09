//! Drawing the Ethernet panel: the table of interfaces, the detail of the one under the
//! cursor and a line below.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::{Load, palette};

use crate::{
    model::{Link, LinkKind, LinkState},
    nm::Failure,
    panel::EthernetPanel,
};

const NAME: usize = 16;
const STATE: usize = 15;
const CABLE: usize = 13;
const SPEED: usize = 12;
const DETAIL: u16 = 6;

pub fn draw(panel: &mut EthernetPanel, frame: &mut Frame, area: Rect) {
    match &panel.status {
        Load::Idle | Load::Loading => say(frame, area, &t!("loading"), palette::muted()),
        Load::Failed(Failure::Unavailable) => say(frame, area, &t!("unavailable"), palette::warn()),
        Load::Failed(Failure::Other(error)) => {
            say(frame, area, &t!("failed", error = error), palette::bad());
        }
        Load::Ready(snapshot) if snapshot.links.is_empty() => {
            say(frame, area, &t!("no_interface"), palette::warn());
        }
        Load::Ready(_) => show(panel, frame, area),
    }
}

fn say(frame: &mut Frame, area: Rect, text: &str, color: Color) {
    let line = Line::styled(format!(" {text}"), Style::new().fg(color));
    frame.render_widget(Paragraph::new(line), area);
}

fn show(panel: &mut EthernetPanel, frame: &mut Frame, area: Rect) {
    let [head, list, detail, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(DETAIL),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(titles()), head);
    panel
        .scroll
        .reveal(panel.cursor(), usize::from(list.height));
    let lines = rows(panel);
    let count = lines.len();
    panel.scroll.show(frame, list, lines);
    sysdeck_panel::click::list(list, panel.scroll.offset(), count, panel.cursor());
    if let Some(link) = panel.current() {
        frame.render_widget(Paragraph::new(details(link)), detail);
    }
    let deleting = panel
        .deleting
        .as_ref()
        .map(|name| (t!("confirm_delete_bond", name = name), palette::warn()));
    let working = (panel.pending > 0).then(|| (t!("working"), palette::muted()));
    let failed = panel
        .notice
        .as_ref()
        .map(|n| (n.as_str().into(), palette::bad()));
    if let Some((text, color)) = deleting.or(failed).or(working) {
        let line = Line::styled(format!(" {text}"), Style::new().fg(color));
        frame.render_widget(Paragraph::new(line), foot);
    }
}

fn titles() -> Line<'static> {
    let text = format!(
        "  {}{}{}{}{}",
        fit(&t!("col_name"), NAME),
        fit(&t!("col_state"), STATE),
        fit(&t!("col_cable"), CABLE),
        fit(&t!("col_speed"), SPEED),
        t!("col_address"),
    );
    Line::styled(text, Style::new().fg(palette::muted()))
}

fn rows(panel: &EthernetPanel) -> Vec<Line<'static>> {
    let cursor = panel.cursor();
    panel
        .links()
        .iter()
        .enumerate()
        .map(|(at, link)| row(link, at == cursor))
        .collect()
}

fn row(link: &Link, under_cursor: bool) -> Line<'static> {
    let marker = if under_cursor { "\u{25b8} " } else { "  " };
    let (word, color) = state(link.state);
    let cable = if link.carrier {
        t!("cable_plugged")
    } else {
        t!("cable_unplugged")
    };
    let speed = link
        .speed_mbps
        .map_or_else(|| "-".to_owned(), |mbps| format!("{mbps} Mb/s"));
    let address = link.addresses.first().map_or("-", String::as_str);
    let line = Line::from(vec![
        Span::raw(marker),
        Span::styled(fit(&link.name, NAME), Style::new().fg(palette::text())),
        Span::styled(fit(&word, STATE), Style::new().fg(color)),
        Span::raw(fit(&cable, CABLE)),
        Span::raw(fit(&speed, SPEED)),
        Span::styled(address.to_owned(), Style::new().fg(palette::muted())),
    ]);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

fn state(state: LinkState) -> (String, Color) {
    match state {
        LinkState::Unavailable => (t!("state_unavailable").into_owned(), palette::muted()),
        LinkState::Disconnected => (t!("state_disconnected").into_owned(), palette::text()),
        LinkState::Connecting => (t!("state_connecting").into_owned(), palette::warn()),
        LinkState::Connected => (t!("state_connected").into_owned(), palette::good()),
    }
}

/// What is known about the interface under the cursor.
fn details(link: &Link) -> Vec<Line<'static>> {
    let list = |items: Vec<&String>| {
        if items.is_empty() {
            "-".to_owned()
        } else {
            items
                .into_iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        }
    };
    let addresses = list(link.addresses.iter().chain(&link.addresses6).collect());
    let gateways = list(link.gateway.iter().chain(&link.gateway6).collect());
    let dns = list(link.dns.iter().chain(&link.dns6).collect());
    let profile = if link.profile.is_some() {
        t!("profile_saved")
    } else {
        t!("profile_none")
    };
    [
        (t!("detail_mac"), link.mac.clone()),
        (t!("detail_addresses"), addresses),
        (t!("detail_gateway"), gateways),
        (t!("detail_dns"), dns),
        (t!("detail_profile"), profile.into_owned()),
        (t!("detail_bond"), bond_text(link)),
    ]
    .into_iter()
    .map(|(label, value)| {
        Line::from(vec![
            Span::styled(
                format!(" {}", fit(&label, 12)),
                Style::new().fg(palette::muted()),
            ),
            Span::styled(value, Style::new().fg(palette::text())),
        ])
    })
    .collect()
}

/// What a bond is made of, or which bond an interface is part of; a dash for the rest.
fn bond_text(link: &Link) -> String {
    match (&link.kind, &link.master) {
        (LinkKind::Bond, _) => {
            let mode = link.bond_mode.as_deref().unwrap_or("-");
            let members = if link.members.is_empty() {
                "-".to_owned()
            } else {
                link.members.join(", ")
            };
            t!("bond_summary", mode = mode, members = members).into_owned()
        }
        (LinkKind::Wired, Some(bond)) => t!("bond_member_of", bond = bond).into_owned(),
        (LinkKind::Wired, None) => "-".to_owned(),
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
