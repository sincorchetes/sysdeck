//! Drawing the Mobile panel: the modems, the profiles, the detail of the line under the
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
    model::{LinkState, Lock, Modem, Profile, Row, Technology},
    nm::Failure,
    panel::MobilePanel,
};

const NAME: usize = 24;
const STATE: usize = 15;
const OPERATOR: usize = 16;
const TECH: usize = 6;
const SIGNAL: usize = 8;
const SIM: usize = 14;
const APN: usize = 26;
const USER: usize = 18;
const DETAIL: u16 = 4;

pub fn draw(panel: &mut MobilePanel, frame: &mut Frame, area: Rect) {
    match &panel.status {
        Load::Idle | Load::Loading => say(frame, area, &t!("loading"), palette::muted()),
        Load::Failed(Failure::Unavailable) => say(frame, area, &t!("unavailable"), palette::warn()),
        Load::Failed(Failure::Other(error)) => {
            say(frame, area, &t!("failed", error = error), palette::bad());
        }
        Load::Ready(snapshot) if snapshot.modems.is_empty() && snapshot.profiles.is_empty() => {
            say(frame, area, &t!("no_modems_no_profiles"), palette::muted());
        }
        Load::Ready(_) => show(panel, frame, area),
    }
}

fn say(frame: &mut Frame, area: Rect, text: &str, color: Color) {
    let line = Line::styled(format!(" {text}"), Style::new().fg(color));
    frame.render_widget(Paragraph::new(line), area);
}

fn show(panel: &mut MobilePanel, frame: &mut Frame, area: Rect) {
    let [list, detail, foot] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(DETAIL),
        Constraint::Length(1),
    ])
    .areas(area);
    let (lines, cursor_line, row_lines) = lines(panel);
    panel.scroll.reveal(cursor_line, usize::from(list.height));
    panel.scroll.show(frame, list, lines);
    let cursor_row = row_lines
        .iter()
        .position(|l| *l == cursor_line)
        .unwrap_or(0);
    sysdeck_panel::click::lines_of_rows(list, panel.scroll.offset(), &row_lines, cursor_row);
    frame.render_widget(Paragraph::new(details(panel)), detail);
    let deleting = panel
        .deleting
        .as_ref()
        .map(|asked| (t!("confirm_delete", name = asked.name), palette::warn()));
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

fn heading(text: String) -> Line<'static> {
    Line::styled(format!("  {text}"), Style::new().fg(palette::muted()))
}

/// The lines of the list, and which of them the cursor is on: the titles of the modems, the
/// modems, a blank line, the titles of the profiles and the profiles.
/// The lines of the list, the line of the cursor, and the line each row is on.
fn lines(panel: &MobilePanel) -> (Vec<Line<'static>>, usize, Vec<usize>) {
    let Some(snapshot) = panel.snapshot() else {
        return (vec![], 0, vec![]);
    };
    let cursor = panel.current();
    let mut lines = vec![heading(modem_titles())];
    let mut row_lines = vec![];
    let mut at = 0;
    for (index, modem) in snapshot.modems.iter().enumerate() {
        if cursor == Some(Row::Modem(index)) {
            at = lines.len();
        }
        row_lines.push(lines.len());
        lines.push(modem_row(modem, cursor == Some(Row::Modem(index))));
    }
    if snapshot.modems.is_empty() {
        lines.push(heading(t!("no_modems").into_owned()));
    }
    lines.push(Line::raw(""));
    lines.push(heading(profile_titles()));
    for (index, profile) in snapshot.profiles.iter().enumerate() {
        if cursor == Some(Row::Profile(index)) {
            at = lines.len();
        }
        row_lines.push(lines.len());
        lines.push(profile_row(profile, cursor == Some(Row::Profile(index))));
    }
    (lines, at, row_lines)
}

fn modem_titles() -> String {
    format!(
        "{}{}{}{}{}{}{}",
        fit(&t!("col_modem"), NAME),
        fit(&t!("col_state"), STATE),
        fit(&t!("col_operator"), OPERATOR),
        fit(&t!("col_network"), TECH),
        fit(&t!("col_signal"), SIGNAL),
        fit(&t!("col_sim"), SIM),
        t!("col_address"),
    )
}

fn profile_titles() -> String {
    format!(
        "{}{}{}{}",
        fit(&t!("col_profile"), NAME),
        fit(&t!("col_apn"), APN),
        fit(&t!("col_user"), USER),
        t!("col_roaming"),
    )
}

fn marked(line: Line<'static>, under_cursor: bool) -> Line<'static> {
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

fn modem_row(modem: &Modem, under_cursor: bool) -> Line<'static> {
    let marker = if under_cursor { "\u{25b8} " } else { "  " };
    let (word, color) = state(modem.state);
    let signal = modem
        .signal
        .map_or_else(|| "-".to_owned(), |s| format!("{s}%"));
    let (sim, sim_color) = sim(modem.lock);
    let address = modem.addresses.first().map_or("-", String::as_str);
    marked(
        Line::from(vec![
            Span::raw(marker),
            Span::styled(fit(&modem.name, NAME), Style::new().fg(palette::text())),
            Span::styled(fit(&word, STATE), Style::new().fg(color)),
            Span::raw(fit(modem.operator.as_deref().unwrap_or("-"), OPERATOR)),
            Span::raw(fit(&technology(modem.technology), TECH)),
            Span::raw(fit(&signal, SIGNAL)),
            Span::styled(fit(&sim, SIM), Style::new().fg(sim_color)),
            Span::styled(address.to_owned(), Style::new().fg(palette::muted())),
        ]),
        under_cursor,
    )
}

fn profile_row(profile: &Profile, under_cursor: bool) -> Line<'static> {
    let marker = if under_cursor { "\u{25b8} " } else { "  " };
    let gsm = &profile.gsm;
    let apn = if gsm.apn.is_empty() {
        t!("profile_from_operator").into_owned()
    } else {
        gsm.apn.clone()
    };
    let user = if gsm.username.is_empty() {
        "-".to_owned()
    } else {
        gsm.username.clone()
    };
    let roaming = if gsm.home_only {
        t!("roaming_off")
    } else {
        t!("roaming_on")
    };
    marked(
        Line::from(vec![
            Span::raw(marker),
            Span::styled(fit(&gsm.name, NAME), Style::new().fg(palette::text())),
            Span::raw(fit(&apn, APN)),
            Span::raw(fit(&user, USER)),
            Span::styled(roaming.into_owned(), Style::new().fg(palette::muted())),
        ]),
        under_cursor,
    )
}

fn state(state: LinkState) -> (String, Color) {
    match state {
        LinkState::Unavailable => (t!("state_unavailable").into_owned(), palette::muted()),
        LinkState::Disconnected => (t!("state_disconnected").into_owned(), palette::text()),
        LinkState::Connecting => (t!("state_connecting").into_owned(), palette::warn()),
        LinkState::Connected => (t!("state_connected").into_owned(), palette::good()),
    }
}

fn sim(lock: Lock) -> (String, Color) {
    match lock {
        Lock::Unknown => ("-".to_owned(), palette::muted()),
        Lock::None => (t!("sim_ready").into_owned(), palette::good()),
        Lock::Pin => (t!("sim_pin").into_owned(), palette::warn()),
        Lock::Puk => (t!("sim_puk").into_owned(), palette::bad()),
        Lock::Other => (t!("sim_locked_other").into_owned(), palette::warn()),
    }
}

fn technology(technology: Technology) -> String {
    match technology {
        Technology::Unknown => "-",
        Technology::Gsm => "2G",
        Technology::Umts => "3G",
        Technology::Lte => "4G",
        Technology::Nr => "5G",
    }
    .into()
}

/// What is known about the line under the cursor.
fn details(panel: &MobilePanel) -> Vec<Line<'static>> {
    let rows: Vec<(String, String)> = match panel.current() {
        Some(Row::Modem(at)) => panel.modem(at).map_or_else(Vec::new, |modem| {
            let addresses = if modem.addresses.is_empty() {
                "-".to_owned()
            } else {
                modem.addresses.join(", ")
            };
            vec![
                (t!("detail_address").into_owned(), addresses),
                (t!("detail_sim").into_owned(), sim(modem.lock).0),
            ]
        }),
        Some(Row::Profile(at)) => panel.profile(at).map_or_else(Vec::new, |profile| {
            let number = if profile.gsm.number.is_empty() {
                t!("profile_default").into_owned()
            } else {
                profile.gsm.number.clone()
            };
            vec![
                (t!("detail_number").into_owned(), number),
                (
                    t!("detail_secrets").into_owned(),
                    t!("secrets_kept").into_owned(),
                ),
            ]
        }),
        None => vec![],
    };
    rows.into_iter()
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
