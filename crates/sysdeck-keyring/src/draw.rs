//! Drawing the panel: what the keyring is in, and the table of entries when it is open.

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
    model::{Item, Snapshot, Vault},
    panel::KeyringPanel,
};

const NAME: usize = 28;
const KIND: usize = 10;
const USER: usize = 22;
const CODE: usize = 20;
/// Cells of the bar that counts down the life of a code.
const BAR: usize = 8;

pub fn draw(panel: &mut KeyringPanel, frame: &mut Frame, area: Rect) {
    match &panel.status {
        Load::Idle | Load::Loading => say(frame, area, &t!("loading"), palette::muted()),
        Load::Failed(reason) => say(frame, area, &t!("failed", error = reason), palette::bad()),
        Load::Ready(snapshot) => match snapshot.vault {
            Vault::Missing => say(frame, area, &t!("no_vault"), palette::muted()),
            Vault::Locked => say(frame, area, &t!("is_locked"), palette::warn()),
            Vault::Unlocked => show(panel, frame, area),
        },
    }
}

fn say(frame: &mut Frame, area: Rect, text: &str, color: Color) {
    let line = Line::styled(format!(" {text}"), Style::new().fg(color));
    frame.render_widget(Paragraph::new(line), area);
}

fn show(panel: &mut KeyringPanel, frame: &mut Frame, area: Rect) {
    let [login, head, list, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    let (text, color) = if panel.login_slot() {
        (t!("login_on"), palette::good())
    } else {
        (t!("login_off"), palette::muted())
    };
    say(frame, login, &text, color);
    if panel.items().is_empty() {
        say(frame, list, &t!("no_entries"), palette::muted());
    } else {
        frame.render_widget(Paragraph::new(titles()), head);
        panel
            .scroll
            .reveal(panel.cursor(), usize::from(list.height));
        let lines = rows(panel);
        panel.scroll.show(frame, list, lines);
    }
    let (text, color) = footer(panel);
    if !text.is_empty() {
        say(frame, foot, &text, color);
    }
}

/// What the line below says: a question, a failure, what was done, that something is going
/// on, or else the address of the entry under the cursor.
fn footer(panel: &KeyringPanel) -> (String, Color) {
    if let Some(item) = &panel.deleting {
        return (
            t!("confirm_delete", name = &item.name).into_owned(),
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
    let url = panel.current().map(|item| item.attribute("url").to_owned());
    (url.unwrap_or_default(), palette::muted())
}

fn titles() -> Line<'static> {
    let text = format!(
        "  {}{}{}{}{}",
        fit(&t!("col_name"), NAME),
        fit(&t!("col_kind"), KIND),
        fit(&t!("col_user"), USER),
        fit(&t!("col_code"), CODE),
        t!("col_url"),
    );
    Line::styled(text, Style::new().fg(palette::muted()))
}

fn rows(panel: &KeyringPanel) -> Vec<Line<'static>> {
    let cursor = panel.cursor();
    let Load::Ready(snapshot) = &panel.status else {
        return vec![];
    };
    snapshot
        .items
        .iter()
        .enumerate()
        .map(|(at, item)| row(item, snapshot, at == cursor))
        .collect()
}

fn row(item: &Item, snapshot: &Snapshot, under_cursor: bool) -> Line<'static> {
    let marker = if under_cursor { "\u{25b8} " } else { "  " };
    let (code, code_color) = code(snapshot, &item.id);
    let line = Line::from(vec![
        Span::raw(marker),
        Span::styled(fit(&item.name, NAME), Style::new().fg(palette::text())),
        Span::styled(fit(&item.kind, KIND), Style::new().fg(palette::muted())),
        Span::styled(
            fit(item.attribute("user"), USER),
            Style::new().fg(palette::text()),
        ),
        Span::styled(fit(&code, CODE), Style::new().fg(code_color)),
        Span::styled(
            item.attribute("url").to_owned(),
            Style::new().fg(palette::muted()),
        ),
    ]);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

/// The code of a one-time entry and a bar of what it has left; nothing for the others. The bar
/// turns to a warning in the last seconds.
fn code(snapshot: &Snapshot, id: &str) -> (String, Color) {
    let Some((code, left)) = snapshot.codes.get(id) else {
        return (String::new(), palette::muted());
    };
    let color = if *left <= 5 {
        palette::warn()
    } else {
        palette::good()
    };
    (format!("{code} {} {left}s", bar(*left)), color)
}

/// Eight cells that empty as the seconds go, for a period of up to 30 seconds and more.
fn bar(left: u32) -> String {
    let full = (usize::try_from(left).unwrap_or(BAR) * BAR)
        .div_ceil(30)
        .min(BAR);
    format!(
        "{}{}",
        "\u{2588}".repeat(full),
        "\u{2591}".repeat(BAR - full)
    )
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
