//! The detail of the chosen machine, read from its XML.

use super::{muted, problem};
use crate::{
    panel::MachinesPanel,
    text::{clean, memory},
    work::Read,
};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_libvirt::DomainInfo;
use sysdeck_panel::palette;

const LABEL_WIDTH: usize = 12;

pub fn draw(panel: &MachinesPanel, frame: &mut Frame, area: Rect) {
    let Some(open) = &panel.open else {
        return;
    };
    let Some(machine) = panel.list().iter().find(|m| m.uuid() == open.uuid) else {
        return;
    };
    let mut lines = vec![heading(machine)];
    match &open.read {
        None => lines.push(muted(&t!("reading"))),
        Some(Err(error)) => lines.push(muted(&problem(error, panel.hypervisor.connection()))),
        Some(Ok(Read::Unreadable)) => lines.push(muted(&t!("detail_unreadable"))),
        Some(Ok(Read::Shown(detail))) => {
            lines.extend(detail.lines.iter().map(|(key, value)| field(key, value)));
            lines.extend(detail.locked.iter().map(|key| locked(key)));
            if detail.unmapped > 0 {
                lines.push(muted(&t!("detail_unmapped", count = detail.unmapped)));
            }
        }
    }
    frame.render_widget(Paragraph::new(lines), area);
}

fn heading(machine: &DomainInfo) -> Line<'static> {
    let words = t!(
        "detail_title",
        name = clean(machine.name().as_str(), 60),
        uuid = machine.uuid().to_string(),
        memory = memory(machine.memory_kib())
    );
    Line::styled(
        format!(" {words}"),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )
}

fn field(key: &str, value: &str) -> Line<'static> {
    let label = clean(&t!(key), LABEL_WIDTH);
    Line::from(vec![
        Span::styled(
            format!("   {label:<LABEL_WIDTH$} "),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(clean(value, 160), Style::new().fg(palette::text())),
    ])
}

/// A reason that locks the machine: it can be looked at and started, and nothing else.
fn locked(key: &str) -> Line<'static> {
    Line::styled(
        format!("   {} {}", t!("detail_locked"), t!(key)),
        Style::new().fg(palette::warn()),
    )
}
