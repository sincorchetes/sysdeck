//! Drawing the Virtual panel: the table of interfaces, the detail of the one under the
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
    model::{Kind, Link, LinkState},
    nm::Failure,
    panel::VirtualPanel,
};

const NAME: usize = 16;
const KIND: usize = 9;
const STATE: usize = 15;
const MADE: usize = 28;
const DETAIL: u16 = 5;

pub fn draw(panel: &mut VirtualPanel, frame: &mut Frame, area: Rect) {
    match &panel.status {
        Load::Idle | Load::Loading => say(frame, area, &t!("loading"), palette::muted()),
        Load::Failed(Failure::Unavailable) => say(frame, area, &t!("unavailable"), palette::warn()),
        Load::Failed(Failure::Other(error)) => {
            say(frame, area, &t!("failed", error = error), palette::bad());
        }
        Load::Ready(snapshot) if snapshot.links.is_empty() => {
            say(frame, area, &t!("no_interface"), palette::muted());
        }
        Load::Ready(_) => show(panel, frame, area),
    }
}

fn say(frame: &mut Frame, area: Rect, text: &str, color: Color) {
    let line = Line::styled(format!(" {text}"), Style::new().fg(color));
    frame.render_widget(Paragraph::new(line), area);
}

fn show(panel: &mut VirtualPanel, frame: &mut Frame, area: Rect) {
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
        .map(|(name, _)| (t!("confirm_delete", name = name), palette::warn()));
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
        fit(&t!("col_kind"), KIND),
        fit(&t!("col_state"), STATE),
        fit(&t!("col_made"), MADE),
        t!("col_address"),
    );
    Line::styled(text, Style::new().fg(palette::muted()))
}

fn rows(panel: &VirtualPanel) -> Vec<Line<'static>> {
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
    let address = link.addresses.first().map_or("-", String::as_str);
    let line = Line::from(vec![
        Span::raw(marker),
        Span::styled(fit(&link.name, NAME), Style::new().fg(palette::text())),
        Span::styled(
            fit(&kind(link.kind), KIND),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(fit(&word, STATE), Style::new().fg(color)),
        Span::raw(fit(&made_of(link), MADE)),
        Span::styled(address.to_owned(), Style::new().fg(palette::muted())),
    ]);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

fn kind(kind: Kind) -> String {
    match kind {
        Kind::Bridge => t!("kind_bridge").into_owned(),
        Kind::Vlan => t!("kind_vlan").into_owned(),
        Kind::Pppoe => t!("kind_pppoe").into_owned(),
        Kind::Gre => "GRE".into(),
        Kind::Ipip => "IPIP".into(),
        Kind::Vxlan => "VXLAN".into(),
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

/// What a bridge is made of, or what a VLAN is on and its id; a dash when it is not known.
fn made_of(link: &Link) -> String {
    match link.kind {
        Kind::Bridge if link.members.is_empty() => "-".to_owned(),
        Kind::Bridge => t!("made_bridge", members = link.members.join(", ")).into_owned(),
        Kind::Vlan => match (&link.parent, link.vlan_id) {
            (Some(parent), Some(id)) => t!("made_vlan", parent = parent, id = id).into_owned(),
            _ => "-".to_owned(),
        },
        Kind::Pppoe => match (&link.parent, link.user.is_empty()) {
            (Some(parent), false) => {
                t!("made_pppoe", parent = parent, user = link.user).into_owned()
            }
            _ => "-".to_owned(),
        },
        Kind::Gre | Kind::Ipip if link.remote.is_empty() => "-".to_owned(),
        Kind::Gre | Kind::Ipip => {
            let local = if link.local.is_empty() {
                "*"
            } else {
                &link.local
            };
            t!("made_tunnel", local = local, remote = link.remote).into_owned()
        }
        Kind::Vxlan => match link.vlan_id {
            Some(id) if link.remote.is_empty() => t!("made_vxlan_alone", id = id).into_owned(),
            Some(id) => t!("made_vxlan", id = id, remote = link.remote).into_owned(),
            None => "-".to_owned(),
        },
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
    let mac = if link.mac.is_empty() {
        "-".to_owned()
    } else {
        link.mac.clone()
    };
    [
        (t!("detail_mac"), mac),
        (t!("detail_addresses"), addresses),
        (t!("detail_gateway"), gateways),
        (t!("detail_dns"), dns),
        (t!("detail_profile"), profile.into_owned()),
    ]
    .into_iter()
    .map(|(label, value)| {
        Line::from(vec![
            Span::styled(
                format!(" {}", fit(&label, 14)),
                Style::new().fg(palette::muted()),
            ),
            Span::styled(value, Style::new().fg(palette::text())),
        ])
    })
    .collect()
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
