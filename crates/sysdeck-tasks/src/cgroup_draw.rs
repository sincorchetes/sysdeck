//! The lines of the cgroup tree: the sort line, the column names and one row per cgroup,
//! indented by how deep it sits.

use ratatui::{
    style::{Modifier, Style},
    text::Line,
};
use rust_i18n::t;
use sysdeck_panel::{Load, palette};

use crate::{
    cells::{self, Cells},
    cgroups::{CgroupView, Row},
    draw::sort_label,
    table,
};

/// Spaces added to the name for each level the cgroup sits down.
const INDENT: usize = 2;
const FOLDED: &str = "▸ ";
const UNFOLDED: &str = "▾ ";
const LEAF: &str = "  ";

/// The lines above the table: the sort line, a warning when the user's systemd was not
/// read, and the column names once there is something to name them for.
pub fn head(view: &CgroupView, width: usize) -> Vec<Line<'static>> {
    let mut note = t!("sorted_by", key = sort_label(view.sort)).into_owned();
    if let Load::Ready(reading) = &view.list {
        let total = reading.units.len();
        note.push_str(&format!(" · {}", t!("cgroup_summary", total = total)));
    }
    let mut lines = vec![Line::styled(note, Style::new().fg(palette::MUTED))];
    if let Load::Ready(reading) = &view.list {
        if !reading.user_manager {
            lines.push(Line::styled(
                t!("cgroup_note.no_session").into_owned(),
                Style::new().fg(palette::WARN),
            ));
        }
        if !reading.units.is_empty() {
            lines.push(Line::styled(
                table::line(width, &header()),
                Style::new()
                    .fg(palette::ACCENT)
                    .add_modifier(Modifier::BOLD),
            ));
        }
    }
    lines
}

pub fn body(view: &CgroupView, width: usize) -> Vec<Line<'static>> {
    match &view.list {
        Load::Idle | Load::Loading => vec![Line::from(t!("cgroup_loading").into_owned())],
        Load::Failed(reason) => {
            vec![Line::from(t!("cgroup_error", reason = reason).into_owned())]
        }
        Load::Ready(reading) if reading.units.is_empty() => {
            vec![Line::from(t!("cgroup_empty").into_owned())]
        }
        Load::Ready(_) => {
            let rows = view.rows();
            let selected = view.selected_index(rows.len());
            let highlight = Style::new().add_modifier(Modifier::REVERSED);
            rows.iter()
                .enumerate()
                .map(|(at, row)| {
                    let line = Line::from(table::line(width, &row_cells(view, row)));
                    if at == selected {
                        line.patch_style(highlight)
                    } else {
                        line
                    }
                })
                .collect()
        }
    }
}

/// The column names: the same as the services', but the first one is not a service.
fn header() -> Cells {
    let mut names = cells::header();
    names[0] = t!("col.cgroup").into_owned();
    names
}

/// The cells of one row, the name indented and marked as folded, unfolded or neither.
fn row_cells(view: &CgroupView, row: &Row) -> Cells {
    let marker = match (row.has_children, view.is_folded(row.usage)) {
        (false, _) => LEAF,
        (true, true) => FOLDED,
        (true, false) => UNFOLDED,
    };
    let mut cells = cells::row(row.usage);
    cells[0] = format!(
        "{}{marker}{}",
        " ".repeat(row.depth * INDENT),
        row.usage.name
    );
    cells
}

#[cfg(test)]
mod tests;
