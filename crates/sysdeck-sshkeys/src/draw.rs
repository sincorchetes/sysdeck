//! Drawing the panel: the table of keys, and a line below with the fingerprint of the one
//! under the cursor, or what has to be said.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::{Load, palette};

use sysdeck_strength::Strength;

use crate::{
    kex::Kex,
    model::{self, Key, Private},
    panel::SshKeysPanel,
};

const NAME: usize = 24;
const KIND: usize = 13;
const STRENGTH: usize = 10;
const LOCK: usize = 16;
const AGENT: usize = 9;

pub fn draw(panel: &mut SshKeysPanel, frame: &mut Frame, area: Rect) {
    match &panel.status {
        Load::Idle | Load::Loading => say(frame, area, &t!("loading"), palette::muted()),
        Load::Failed(reason) => say(frame, area, &t!("failed", error = reason), palette::bad()),
        Load::Ready(snapshot) if snapshot.keys.is_empty() => {
            say(
                frame,
                area,
                &t!("no_keys", folder = &snapshot.folder),
                palette::muted(),
            );
        }
        Load::Ready(_) => show(panel, frame, area),
    }
}

fn say(frame: &mut Frame, area: Rect, text: &str, color: Color) {
    let line = Line::styled(format!(" {text}"), Style::new().fg(color));
    frame.render_widget(Paragraph::new(line), area);
}

/// What the line above the table says of the key exchange of this OpenSSH.
fn kex_line(kex: &Kex) -> (String, Color) {
    match kex {
        Kex::On(names) => (
            t!("kex_on", name = names.first().map_or("", String::as_str)).into_owned(),
            palette::good(),
        ),
        Kex::Missing => (t!("kex_missing").into_owned(), palette::warn()),
        Kex::Off => (t!("kex_off").into_owned(), palette::warn()),
        Kex::Unknown => (t!("kex_unknown").into_owned(), palette::muted()),
    }
}

fn show(panel: &mut SshKeysPanel, frame: &mut Frame, area: Rect) {
    let [kex, head, list, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    if let Load::Ready(snapshot) = &panel.status {
        let (text, color) = kex_line(&snapshot.kex);
        say(frame, kex, &text, color);
    }
    frame.render_widget(Paragraph::new(titles()), head);
    panel
        .scroll
        .reveal(panel.cursor(), usize::from(list.height));
    let lines = rows(panel);
    panel.scroll.show(frame, list, lines);
    let (text, color) = footer(panel);
    if !text.is_empty() {
        say(frame, foot, &text, color);
    }
}

/// What the line below says: a question, a failure, what was done, that something is going
/// on, or else the fingerprint of the key under the cursor.
fn footer(panel: &SshKeysPanel) -> (String, Color) {
    if let Some(target) = &panel.deleting {
        return (
            t!("confirm_delete", name = &target.name).into_owned(),
            palette::warn(),
        );
    }
    if let Some(notice) = &panel.notice {
        return (notice.clone(), palette::bad());
    }
    if let Some(info) = &panel.info {
        return (info.clone(), palette::good());
    }
    if panel.pending > 0 {
        return (t!("working").into_owned(), palette::muted());
    }
    let print = panel.current().map(|key| key.fingerprint.clone());
    (print.unwrap_or_default(), palette::muted())
}

fn titles() -> Line<'static> {
    let text = format!(
        "  {}{}{}{}{}{}",
        fit(&t!("col_name"), NAME),
        fit(&t!("col_kind"), KIND),
        fit(&t!("col_strength"), STRENGTH),
        fit(&t!("col_passphrase"), LOCK),
        fit(&t!("col_agent"), AGENT),
        t!("col_comment"),
    );
    Line::styled(text, Style::new().fg(palette::muted()))
}

fn rows(panel: &SshKeysPanel) -> Vec<Line<'static>> {
    let cursor = panel.cursor();
    let Load::Ready(snapshot) = &panel.status else {
        return vec![];
    };
    snapshot
        .keys
        .iter()
        .enumerate()
        .map(|(at, key)| {
            row(
                key,
                snapshot.in_agent(key),
                snapshot.agent.is_some(),
                at == cursor,
            )
        })
        .collect()
}

fn row(key: &Key, in_agent: bool, has_agent: bool, under_cursor: bool) -> Line<'static> {
    let marker = if under_cursor { "\u{25b8} " } else { "  " };
    let (lock, lock_color) = match key.private {
        Private::Missing => (t!("lock_missing"), palette::muted()),
        Private::Open => (t!("lock_open"), palette::warn()),
        Private::Locked => (t!("lock_locked"), palette::good()),
    };
    let (agent, agent_color) = match (has_agent, in_agent) {
        (false, _) => ("-".into(), palette::muted()),
        (true, true) => (t!("agent_yes"), palette::good()),
        (true, false) => (t!("agent_no"), palette::muted()),
    };
    let (strength, strength_color) = match model::strength(&key.kind) {
        Some(level @ Strength::Weak) => (level.word(), palette::bad()),
        Some(level @ Strength::Moderate) => (level.word(), palette::warn()),
        Some(level @ Strength::Strong) => (level.word(), palette::good()),
        None => (t!("strength_unknown").into_owned(), palette::muted()),
    };
    let line = Line::from(vec![
        Span::raw(marker),
        Span::styled(fit(&key.name, NAME), Style::new().fg(palette::text())),
        Span::styled(fit(&key.kind, KIND), Style::new().fg(palette::muted())),
        Span::styled(fit(&strength, STRENGTH), Style::new().fg(strength_color)),
        Span::styled(fit(&lock, LOCK), Style::new().fg(lock_color)),
        Span::styled(fit(&agent, AGENT), Style::new().fg(agent_color)),
        Span::styled(key.comment.clone(), Style::new().fg(palette::text())),
    ]);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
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
