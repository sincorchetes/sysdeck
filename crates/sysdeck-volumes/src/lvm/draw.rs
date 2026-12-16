//! Drawing the tab: the groups with their volumes and devices, and a line below.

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
    model::{Lv, Pv, Row, Snapshot, Vg},
    panel::{LvmPanel, words},
    storage::Trouble,
};
use crate::{confirm::Confirm, format::size};

const NAME: usize = 32;
const SIZE: usize = 12;
const FREE: usize = 12;

pub fn draw(panel: &mut LvmPanel, frame: &mut Frame, area: Rect) {
    match &panel.status {
        Load::Idle | Load::Loading => say(frame, area, &t!("lvm_loading"), palette::muted()),
        Load::Failed(Trouble::NoService) => {
            say(frame, area, &words(&Trouble::NoService), palette::warn())
        }
        Load::Failed(trouble) => say(
            frame,
            area,
            &t!("lvm_failed", error = words(trouble)),
            palette::bad(),
        ),
        Load::Ready(snapshot) if snapshot.groups.is_empty() => {
            say(frame, area, &t!("no_groups"), palette::muted())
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

fn show(panel: &mut LvmPanel, frame: &mut Frame, area: Rect) {
    let [head, list, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(area);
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

fn footer(panel: &LvmPanel) -> (String, Color) {
    if let Some(question) = panel.confirm.as_ref().and_then(Confirm::question) {
        return (question.to_owned(), palette::warn());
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
        "  {}{}{}{}",
        fit(&t!("lvm_col_name"), NAME),
        fit(&t!("col_size"), SIZE),
        fit(&t!("col_free"), FREE),
        t!("col_state"),
    );
    Line::styled(text, Style::new().fg(palette::muted()))
}

fn rows(panel: &LvmPanel) -> Vec<Line<'static>> {
    let Some(snapshot) = panel.snapshot() else {
        return vec![];
    };
    let cursor = panel.cursor();
    snapshot
        .rows()
        .into_iter()
        .enumerate()
        .filter_map(|(at, row)| line(snapshot, row, at == cursor))
        .collect()
}

fn line(snapshot: &Snapshot, row: Row, under_cursor: bool) -> Option<Line<'static>> {
    let marker = if under_cursor { "\u{25b8} " } else { "  " };
    let (indent, name, bytes, free, state, color) = match row {
        Row::Group(g) => group(snapshot.groups.get(g)?),
        Row::Volume(g, v) => volume(snapshot.groups.get(g)?.volumes.get(v)?),
        Row::Device(g, d) => device(snapshot.groups.get(g)?.devices.get(d)?),
    };
    let line = Line::from(vec![
        Span::raw(marker),
        Span::styled(
            fit(&format!("{indent}{name}"), NAME),
            Style::new().fg(palette::text()),
        ),
        Span::styled(fit(&bytes, SIZE), Style::new().fg(palette::text())),
        Span::styled(fit(&free, FREE), Style::new().fg(palette::muted())),
        Span::styled(state, Style::new().fg(color)),
    ]);
    Some(if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    })
}

type Cells = (&'static str, String, String, String, String, Color);

fn group(vg: &Vg) -> Cells {
    let (state, color) = if vg.missing > 0 {
        (
            t!("state_missing", count = vg.missing).into_owned(),
            palette::bad(),
        )
    } else {
        (
            t!("state_devices", count = vg.devices.len()).into_owned(),
            palette::good(),
        )
    };
    (
        "",
        vg.name.clone(),
        size(vg.size),
        size(vg.free),
        state,
        color,
    )
}

fn volume(lv: &Lv) -> Cells {
    let (state, color) = if !lv.is_plain() {
        (
            t!("state_kind", kind = &lv.kind).into_owned(),
            palette::muted(),
        )
    } else if lv.active {
        (t!("state_active").into_owned(), palette::good())
    } else {
        (t!("state_inactive").into_owned(), palette::muted())
    };
    (
        "  ",
        lv.name.clone(),
        size(lv.size),
        String::new(),
        state,
        color,
    )
}

fn device(pv: &Pv) -> Cells {
    let state = t!("state_used", used = size(pv.used())).into_owned();
    (
        "  ",
        pv.device.clone(),
        size(pv.size),
        size(pv.free),
        state,
        palette::muted(),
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
