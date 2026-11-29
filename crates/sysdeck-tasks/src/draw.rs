//! Drawing of the Tasks work area: the meters, the sort line, the column header and
//! the services (or the processes, see [`crate::proc_draw`]).

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_core::usage::UnitUsage;
use sysdeck_panel::{Load, palette};

use crate::{
    cells, meters,
    panel::{TasksPanel, View},
    proc_draw,
    sort::SortKey,
    table::{self, name_width},
};

pub fn draw(panel: &mut TasksPanel, frame: &mut Frame, area: Rect) {
    let meter_lines = meters::lines(&panel.host, usize::from(area.width));
    // The meters never take more than half the area, so the services stay visible.
    let meter_height = meter_lines.len().min(usize::from(area.height / 2)) as u16;
    let [top, head, content] = Layout::vertical([
        Constraint::Length(meter_height),
        Constraint::Length(2),
        Constraint::Min(0),
    ])
    .areas(area);
    let (head_lines, lines) = match panel.view {
        View::Services => {
            let width = name_width(area.width);
            (header(panel, width), body(&panel.usage, width))
        }
        View::Processes => {
            let width = usize::from(area.width);
            (
                proc_draw::head(&panel.processes, width),
                proc_draw::body(&panel.processes, width),
            )
        }
    };
    frame.render_widget(Paragraph::new(meter_lines), top);
    frame.render_widget(Paragraph::new(head_lines), head);
    panel.scroll.show(frame, content, lines);
}

/// The sort line, then the column names once there are services to name them for.
fn header(panel: &TasksPanel, width: usize) -> Vec<Line<'static>> {
    let sorted_by = t!("sorted_by", key = sort_label(panel.sort)).into_owned();
    let mut lines = vec![Line::styled(sorted_by, Style::new().fg(palette::MUTED))];
    if matches!(&panel.usage, Load::Ready(units) if !units.is_empty()) {
        lines.push(Line::styled(
            table::line(width, &cells::header()),
            Style::new()
                .fg(palette::ACCENT)
                .add_modifier(Modifier::BOLD),
        ));
    }
    lines
}

fn body(usage: &Load<Vec<UnitUsage>>, width: usize) -> Vec<Line<'static>> {
    match usage {
        Load::Idle | Load::Loading => vec![Line::from(t!("loading").into_owned())],
        Load::Failed(reason) => vec![Line::from(t!("error", reason = reason).into_owned())],
        Load::Ready(units) if units.is_empty() => vec![Line::from(t!("empty").into_owned())],
        Load::Ready(units) => units
            .iter()
            .map(|u| Line::from(table::line(width, &cells::row(u))))
            .collect(),
    }
}

fn sort_label(key: SortKey) -> String {
    match key {
        SortKey::Cpu => t!("sort.cpu").into_owned(),
        SortKey::Memory => t!("sort.memory").into_owned(),
        SortKey::Tasks => t!("sort.tasks").into_owned(),
        SortKey::Io => t!("sort.io").into_owned(),
        SortKey::Name => t!("sort.name").into_owned(),
    }
}

#[cfg(test)]
mod tests;
