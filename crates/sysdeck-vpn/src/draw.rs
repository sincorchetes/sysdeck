//! Drawing the VPN panel: the table of VPNs and a line below.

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
    model::{Kind, Vpn, VpnState},
    nm::Failure,
    panel::VpnPanel,
};

const NAME: usize = 34;
const KIND: usize = 14;
const STATE: usize = 15;

pub fn draw(panel: &mut VpnPanel, frame: &mut Frame, area: Rect) {
    match &panel.status {
        Load::Idle | Load::Loading => say(frame, area, &t!("loading"), palette::muted()),
        Load::Failed(Failure::Unavailable) => say(frame, area, &t!("unavailable"), palette::warn()),
        Load::Failed(Failure::Other(error)) => {
            say(frame, area, &t!("failed", error = error), palette::bad());
        }
        Load::Ready(snapshot) if snapshot.vpns.is_empty() => {
            say(frame, area, &t!("no_vpns"), palette::muted());
            // The first VPN is imported from here: where its password goes is said, and what
            // happened to the import.
            let [_, foot] =
                Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);
            say_below(panel, frame, foot);
        }
        Load::Ready(_) => show(panel, frame, area),
    }
}

fn say(frame: &mut Frame, area: Rect, text: &str, color: Color) {
    let line = Line::styled(format!(" {text}"), Style::new().fg(color));
    frame.render_widget(Paragraph::new(line), area);
}

fn show(panel: &mut VpnPanel, frame: &mut Frame, area: Rect) {
    let [head, list, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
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
    say_below(panel, frame, foot);
}

/// The line below the list: a question, a failure, what was done, that something is going on,
/// or else where the password of a VPN that is imported goes.
fn say_below(panel: &VpnPanel, frame: &mut Frame, foot: Rect) {
    let deleting = panel
        .deleting_name()
        .map(|name| (t!("confirm_delete", name = name), palette::warn()));
    let failed = panel
        .notice
        .as_ref()
        .map(|n| (n.as_str().into(), palette::bad()));
    let info = panel
        .info
        .as_ref()
        .map(|i| (i.as_str().into(), palette::good()));
    let working = (panel.pending > 0).then(|| (t!("working"), palette::muted()));
    if let Some((text, color)) = deleting
        .or(failed)
        .or(info)
        .or(working)
        .or(passwords(panel))
    {
        let line = Line::styled(format!(" {text}"), Style::new().fg(color));
        frame.render_widget(Paragraph::new(line), foot);
    }
}

/// Where the password of a VPN that is imported goes: to the keyring, or asked each time (and
/// why, if the user wanted the keyring and it is not open).
fn passwords(panel: &VpnPanel) -> Option<(std::borrow::Cow<'static, str>, Color)> {
    let Load::Ready(snapshot) = &panel.status else {
        return None;
    };
    Some(match (panel.keep, snapshot.keyring_open) {
        (true, true) => (t!("passwords_keyring"), palette::good()),
        (_, false) => (t!("passwords_asked_closed"), palette::muted()),
        (false, true) => (t!("passwords_asked"), palette::muted()),
    })
}

fn titles() -> Line<'static> {
    let text = format!(
        "  {}{}{}{}",
        fit(&t!("col_name"), NAME),
        fit(&t!("col_kind"), KIND),
        fit(&t!("col_state"), STATE),
        t!("col_ip"),
    );
    Line::styled(text, Style::new().fg(palette::muted()))
}

fn rows(panel: &VpnPanel) -> Vec<Line<'static>> {
    let cursor = panel.cursor();
    panel
        .vpns()
        .iter()
        .enumerate()
        .map(|(at, vpn)| row(vpn, at == cursor))
        .collect()
}

fn row(vpn: &Vpn, under_cursor: bool) -> Line<'static> {
    let marker = if under_cursor { "\u{25b8} " } else { "  " };
    let (word, color) = state(vpn.state);
    let line = Line::from(vec![
        Span::raw(marker),
        Span::styled(fit(&vpn.name, NAME), Style::new().fg(palette::text())),
        Span::styled(
            fit(&kind(&vpn.kind), KIND),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(fit(&word, STATE), Style::new().fg(color)),
        Span::styled(inside(&vpn.addresses), Style::new().fg(palette::text())),
    ]);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

/// The first address the VPN has, and how many more there are.
fn inside(addresses: &[String]) -> String {
    match addresses {
        [] => String::new(),
        [only] => only.clone(),
        [first, rest @ ..] => format!("{first} +{}", rest.len()),
    }
}

fn kind(kind: &Kind) -> String {
    match kind {
        Kind::OpenVpn => "OpenVPN".to_owned(),
        Kind::WireGuard => "WireGuard".to_owned(),
        Kind::Other(plugin) if plugin.is_empty() => t!("kind_other").into_owned(),
        Kind::Other(plugin) => plugin.clone(),
    }
}

fn state(state: VpnState) -> (String, Color) {
    match state {
        VpnState::Inactive => (t!("state_inactive").into_owned(), palette::muted()),
        VpnState::Connecting => (t!("state_connecting").into_owned(), palette::warn()),
        VpnState::Connected => (t!("state_connected").into_owned(), palette::good()),
        VpnState::Disconnecting => (t!("state_disconnecting").into_owned(), palette::warn()),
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
