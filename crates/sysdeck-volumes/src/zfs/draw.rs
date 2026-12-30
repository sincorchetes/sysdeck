//! Drawing the tab: pools with their datasets and snapshots, and a line below.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_core::zfs::listing::{Dataset, Pool, Snapshot as Taken};
use sysdeck_panel::{Load, palette};

use super::{
    model::{Row, Snapshot},
    panel::{ZfsPanel, words},
};
use crate::{
    confirm::Confirm,
    format::{fit, size},
    storage::Trouble,
};

const NAME: usize = 38;
const SIZE: usize = 12;
const USED: usize = 12;

pub fn draw(panel: &mut ZfsPanel, frame: &mut Frame, area: Rect) {
    match &panel.status {
        Load::Idle | Load::Loading => say(frame, area, &t!("zfs_loading"), palette::muted()),
        Load::Failed(Trouble::NoService) => {
            say(frame, area, &words(&Trouble::NoService), palette::warn())
        }
        Load::Failed(trouble) => say(
            frame,
            area,
            &t!("zfs_failed", error = words(trouble)),
            palette::bad(),
        ),
        Load::Ready(snapshot) if snapshot.listing.pools.is_empty() => {
            say(frame, area, &t!("zfs_no_pools"), palette::muted())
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

fn show(panel: &mut ZfsPanel, frame: &mut Frame, area: Rect) {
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

fn footer(panel: &ZfsPanel) -> (String, Color) {
    if let Some(question) = panel.confirm.as_ref().and_then(Confirm::question) {
        return (question.to_owned(), palette::warn());
    }
    if let Some(notice) = &panel.notice {
        (notice.clone(), palette::bad())
    } else if let Some(info) = &panel.info {
        (info.clone(), palette::good())
    } else if panel.pending > 0 {
        (t!("working").into_owned(), palette::muted())
    } else if let Some(left) = panel
        .snapshot()
        .map(|s| s.listing.left_out)
        .filter(|n| *n > 0)
    {
        // What is shown is not all there is (finding A-26 of the audit of 2026-12-29).
        (
            t!("zfs_left_out", count = left).into_owned(),
            palette::warn(),
        )
    } else {
        (String::new(), palette::muted())
    }
}

fn titles() -> Line<'static> {
    let text = format!(
        "  {}{}{}{}",
        fit(&t!("zfs_col_name"), NAME),
        fit(&t!("col_size"), SIZE),
        fit(&t!("col_used"), USED),
        t!("col_state"),
    );
    Line::styled(text, Style::new().fg(palette::muted()))
}

fn rows(panel: &ZfsPanel) -> Vec<Line<'static>> {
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

type Cells = (String, String, String, String, Color);

fn pool(pool: &Pool) -> Cells {
    let color = if pool.health == "ONLINE" {
        palette::good()
    } else {
        palette::bad()
    };
    let state = if pool.scan.is_empty() {
        pool.health.clone()
    } else {
        t!("zfs_state_pool", health = &pool.health, scan = &pool.scan).into_owned()
    };
    (
        pool.name.clone(),
        size(pool.size),
        size(pool.allocated),
        state,
        color,
    )
}

fn dataset(set: &Dataset) -> Cells {
    let name = format!("  {}", set.name);
    let (state, color) = if set.is_locked() {
        (
            t!("zfs_state_locked", at = &set.mountpoint),
            palette::warn(),
        )
    } else if set.is_encrypted() {
        (
            t!("zfs_state_encrypted", at = &set.mountpoint),
            palette::good(),
        )
    } else {
        (set.mountpoint.clone().into(), palette::muted())
    };
    let state = mounted_note(set, state);
    let bytes = size(set.used.saturating_add(set.available));
    (name, bytes, size(set.used), state.into_owned(), color)
}

/// Where a dataset would be is not where it is: a real path says if it is mounted now.
fn mounted_note(
    set: &Dataset,
    state: std::borrow::Cow<'static, str>,
) -> std::borrow::Cow<'static, str> {
    if !set.mountpoint.starts_with('/') {
        return state;
    }
    if set.mounted {
        t!("zfs_state_mounted", state = &state)
    } else {
        t!("zfs_state_not_mounted", state = &state)
    }
}

fn taken(taken: &Taken) -> Cells {
    let name = format!(
        "    @{}",
        taken.name.split_once('@').map_or("", |(_, label)| label)
    );
    (
        name,
        String::new(),
        size(taken.used),
        t!("zfs_state_snapshot").into_owned(),
        palette::muted(),
    )
}

fn line(snapshot: &Snapshot, row: Row, under_cursor: bool) -> Option<Line<'static>> {
    let marker = if under_cursor { "\u{25b8} " } else { "  " };
    let (name, bytes, used, state, color) = match row {
        Row::Pool(at) => pool(snapshot.pool(at)?),
        Row::Dataset(at) => dataset(snapshot.dataset(at)?),
        Row::Snapshot(at) => taken(snapshot.taken(at)?),
    };
    let line = Line::from(vec![
        Span::raw(marker),
        Span::styled(fit(&name, NAME), Style::new().fg(palette::text())),
        Span::styled(fit(&bytes, SIZE), Style::new().fg(palette::text())),
        Span::styled(fit(&used, USED), Style::new().fg(palette::muted())),
        Span::styled(state, Style::new().fg(color)),
    ]);
    Some(if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    })
}

#[cfg(test)]
mod tests;
