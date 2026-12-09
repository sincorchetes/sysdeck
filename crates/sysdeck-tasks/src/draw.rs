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
    cells, cgroup_draw, cgroups, cpu_graph, detail_draw, limit_draw, menu_draw, meters,
    panel::{TasksPanel, View},
    proc_draw,
    sort::SortKey,
    table::{self, name_width},
    unit_text,
};

/// Below this height the graph would crowd out the table, so it is left out.
const MIN_HEIGHT_FOR_GRAPH: u16 = 24;

/// Lines kept above the table even when there is less to say.
const MIN_HEAD_LINES: usize = 2;

pub fn draw(panel: &mut TasksPanel, frame: &mut Frame, area: Rect) {
    let width = usize::from(area.width);
    if let Some(detail) = &panel.processes.detail {
        panel
            .scroll
            .show(frame, area, detail_draw::lines(detail, width));
        return;
    }
    let graph_lines = if area.height >= MIN_HEIGHT_FOR_GRAPH && !panel.cpu_history.is_empty() {
        cpu_graph::lines(&panel.cpu_history, width)
    } else {
        vec![]
    };
    let graph_height = graph_lines.len() as u16;
    let meter_lines = meters::lines(&panel.host, width);
    // The meters never take more than half of what the graph leaves, so the services
    // stay visible.
    let meter_room = (area.height - graph_height) / 2;
    let meter_height = meter_lines.len().min(usize::from(meter_room)) as u16;
    let (head_lines, lines) = match panel.view {
        View::Services => {
            let width = name_width(area.width);
            let selected = panel.selected_service_index();
            (header(panel, width), body(&panel.usage, width, selected))
        }
        View::Processes => {
            let width = usize::from(area.width);
            (
                proc_draw::head(&panel.processes, width),
                proc_draw::body(&panel.processes, width),
            )
        }
        View::Cgroups => {
            let (layout, width) = cgroup_draw::name_width(area.width);
            let processes = cgroups::listed(&panel.processes.list);
            (
                cgroup_draw::head(&panel.cgroups, &panel.processes, layout, width),
                cgroup_draw::body(&panel.cgroups, processes, layout, width),
            )
        }
    };
    // The sort line and the column names, plus a line when there is something to warn of.
    let head_height = head_lines.len().max(MIN_HEAD_LINES) as u16;
    let [graph, top, head, content] = Layout::vertical([
        Constraint::Length(graph_height),
        Constraint::Length(meter_height),
        Constraint::Length(head_height),
        Constraint::Min(0),
    ])
    .areas(area);
    let selected = match panel.view {
        View::Services => Some(panel.selected_service_index()),
        View::Processes => Some(panel.processes.selected_index(lines.len())),
        View::Cgroups => Some(panel.cgroups.selected_index(lines.len())),
    };
    if let Some(selected) = selected {
        panel.scroll.reveal(selected, usize::from(content.height));
    }
    frame.render_widget(Paragraph::new(graph_lines), graph);
    frame.render_widget(Paragraph::new(meter_lines), top);
    frame.render_widget(Paragraph::new(head_lines), head);
    let count = lines.len();
    panel.scroll.show(frame, content, lines);
    if let Some(selected) = selected {
        sysdeck_panel::click::list(content, panel.scroll.offset(), count, selected);
    }
    if let Some(menu) = &panel.processes.menu {
        menu_draw::draw(frame, area, menu);
    }
    if let Some(menu) = &panel.processes.nice_menu {
        menu_draw::draw(frame, area, menu);
    }
    if let Some(menu) = &panel.cgroups.menu {
        menu_draw::draw(frame, area, menu);
    }
    if let Some(prompt) = &panel.cgroups.limit {
        limit_draw::draw(frame, area, prompt);
    }
}

/// The sort line, then the column names once there are services to name them for.
fn header(panel: &TasksPanel, width: usize) -> Vec<Line<'static>> {
    let sorted_by = t!("sorted_by", key = sort_label(panel.sort)).into_owned();
    let mut lines = vec![Line::styled(sorted_by, Style::new().fg(palette::muted()))];
    if let Some(outcome) = &panel.cgroups.outcome {
        lines.push(unit_text::outcome_line(outcome));
    }
    if matches!(&panel.usage, Load::Ready(units) if !units.is_empty()) {
        lines.push(Line::styled(
            table::line(width, &cells::header()),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ));
    }
    lines
}

pub(crate) fn body(
    usage: &Load<Vec<UnitUsage>>,
    width: usize,
    selected: usize,
) -> Vec<Line<'static>> {
    match usage {
        Load::Idle | Load::Loading => vec![Line::from(t!("loading").into_owned())],
        Load::Failed(reason) => vec![Line::from(t!("error", reason = reason).into_owned())],
        Load::Ready(units) if units.is_empty() => vec![Line::from(t!("empty").into_owned())],
        Load::Ready(units) => units
            .iter()
            .enumerate()
            .map(|(i, u)| {
                let line = Line::from(table::line(width, &cells::row(u)));
                if i == selected {
                    line.patch_style(Style::new().add_modifier(Modifier::REVERSED))
                } else {
                    line
                }
            })
            .collect(),
    }
}

pub(crate) fn sort_label(key: SortKey) -> String {
    match key {
        SortKey::Cpu => t!("sort.cpu").into_owned(),
        SortKey::Memory => t!("sort.memory").into_owned(),
        SortKey::Tasks => t!("sort.tasks").into_owned(),
        SortKey::Io => t!("sort.io").into_owned(),
        SortKey::Net => t!("sort.net").into_owned(),
        SortKey::Name => t!("sort.name").into_owned(),
    }
}

#[cfg(test)]
mod tests;
