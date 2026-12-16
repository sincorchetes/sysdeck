//! Drawing the tab: the table of arrays, the devices of the one under the cursor, and a line
//! below.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::{Load, palette};

use super::{
    model::{Array, Member},
    panel::{Confirm, RaidPanel, words},
    storage::Trouble,
};
use crate::format::size;

const NAME: usize = 22;
const LEVEL: usize = 9;
const SIZE: usize = 12;
const STATE: usize = 14;

pub fn draw(panel: &mut RaidPanel, frame: &mut Frame, area: Rect) {
    match &panel.status {
        Load::Idle | Load::Loading => say(frame, area, &t!("loading"), palette::muted()),
        Load::Failed(Trouble::NoService) => {
            say(frame, area, &words(&Trouble::NoService), palette::warn())
        }
        Load::Failed(trouble) => say(
            frame,
            area,
            &t!("failed", error = words(trouble)),
            palette::bad(),
        ),
        Load::Ready(snapshot) if snapshot.arrays.is_empty() => {
            say(frame, area, &t!("no_arrays"), palette::muted())
        }
        Load::Ready(_) => show(panel, frame, area),
    }
}

fn say(frame: &mut Frame, area: Rect, text: &str, color: Color) {
    frame.render_widget(
        Paragraph::new(Line::styled(format!(" {text}"), Style::new().fg(color))),
        area,
    );
}

fn show(panel: &mut RaidPanel, frame: &mut Frame, area: Rect) {
    let members = panel.current().map_or(0, |a| a.members.len());
    let detail = u16::try_from(members + 1)
        .unwrap_or(u16::MAX)
        .min(area.height / 2);
    let [head, list, below, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(detail),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(titles()), head);
    panel
        .scroll
        .reveal(panel.cursor(), usize::from(list.height));
    let lines = rows(panel);
    panel.scroll.show(frame, list, lines);
    if let Some(array) = panel.current() {
        frame.render_widget(Paragraph::new(devices(array)), below);
    }
    let (text, color) = footer(panel);
    if !text.is_empty() {
        say(frame, foot, &text, color);
    }
}

fn footer(panel: &RaidPanel) -> (String, Color) {
    if let Some(Confirm::Stop { name, .. }) = &panel.confirm {
        return (
            t!("confirm_stop", name = name).into_owned(),
            palette::warn(),
        );
    }
    if let Some(notice) = &panel.notice {
        (notice.clone(), palette::bad())
    } else if let Some(info) = &panel.info {
        (info.clone(), palette::good())
    } else if panel.pending > 0 {
        (t!("working").into_owned(), palette::muted())
    } else {
        (String::new(), palette::muted())
    }
}

fn titles() -> Line<'static> {
    let text = format!(
        "  {}{}{}{}{}",
        fit(&t!("col_name"), NAME),
        fit(&t!("col_level"), LEVEL),
        fit(&t!("col_size"), SIZE),
        fit(&t!("col_state"), STATE),
        t!("col_work"),
    );
    Line::styled(text, Style::new().fg(palette::muted()))
}

fn rows(panel: &RaidPanel) -> Vec<Line<'static>> {
    let cursor = panel.cursor();
    panel
        .arrays()
        .iter()
        .enumerate()
        .map(|(at, array)| row(array, at == cursor))
        .collect()
}

fn state(array: &Array) -> (String, Color) {
    if !array.running {
        (t!("state_stopped").into_owned(), palette::muted())
    } else if array.degraded > 0 {
        (
            t!("state_degraded", missing = array.degraded).into_owned(),
            palette::bad(),
        )
    } else {
        (t!("state_ok").into_owned(), palette::good())
    }
}

/// What the array is doing besides serving: `check 42%`.
fn work(array: &Array) -> String {
    match array.sync_action.as_str() {
        "" | "idle" => String::new(),
        action => format!("{action} {}%", array.sync_permille / 10),
    }
}

fn row(array: &Array, under_cursor: bool) -> Line<'static> {
    let marker = if under_cursor { "\u{25b8} " } else { "  " };
    let (word, color) = state(array);
    let name = if array.name.is_empty() {
        array.device.clone()
    } else {
        array.name.clone()
    };
    let line = Line::from(vec![
        Span::raw(marker),
        Span::styled(fit(&name, NAME), Style::new().fg(palette::text())),
        Span::styled(fit(&array.level, LEVEL), Style::new().fg(palette::muted())),
        Span::styled(
            fit(&size(array.size), SIZE),
            Style::new().fg(palette::text()),
        ),
        Span::styled(fit(&word, STATE), Style::new().fg(color)),
        Span::styled(work(array), Style::new().fg(palette::warn())),
    ]);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

fn devices(array: &Array) -> Vec<Line<'static>> {
    let title = Line::styled(
        format!(
            "  {} {}",
            array.device,
            t!("members", count = array.members.len())
        ),
        Style::new().fg(palette::muted()),
    );
    let members = array.members.iter().map(member);
    std::iter::once(title).chain(members).collect()
}

fn member(member: &Member) -> Line<'static> {
    let color = if member.is_faulty() {
        palette::bad()
    } else if member.is_spare() {
        palette::warn()
    } else {
        palette::text()
    };
    let slot = if member.slot < 0 {
        "-".to_owned()
    } else {
        member.slot.to_string()
    };
    let errors = if member.read_errors > 0 {
        format!("  {}", t!("read_errors", count = member.read_errors))
    } else {
        String::new()
    };
    Line::styled(
        format!(
            "    {}  {}  {}{errors}",
            fit(&member.device, 16),
            fit(&slot, 3),
            member.states.join(", ")
        ),
        Style::new().fg(color),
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
