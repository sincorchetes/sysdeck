//! The machines: name, state, virtual CPUs, memory and the two flags.

use crate::{
    panel::MachinesPanel,
    text::{clean, fit, memory},
};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_libvirt::{DomainInfo, DomainState};
use sysdeck_panel::palette;

const NAME_WIDTH: usize = 28;
const STATE_WIDTH: usize = 14;
const CPU_WIDTH: usize = 6;
const MEMORY_WIDTH: usize = 12;

pub fn draw(panel: &mut MachinesPanel, frame: &mut Frame, area: Rect) {
    if panel.list().is_empty() {
        frame.render_widget(Paragraph::new(super::muted(&t!("no_machines"))), area);
        return;
    }
    let cursor = panel.cursor();
    let lines: Vec<_> = panel
        .list()
        .iter()
        .enumerate()
        .map(|(place, machine)| row(line(machine), cursor == Some(place)))
        .collect();
    panel
        .scroll
        .reveal(cursor.unwrap_or(0), usize::from(area.height));
    panel.scroll.show(frame, area, lines);
}

fn line(machine: &DomainInfo) -> Line<'static> {
    let (state, color) = state(machine.state());
    let mut flags = Vec::new();
    if machine.autostart() {
        flags.push(t!("flag_autostart").into_owned());
    }
    if !machine.persistent() {
        flags.push(t!("flag_transient").into_owned());
    }
    Line::from(vec![
        Span::raw(" "),
        Span::styled(
            fit(machine.name().as_str(), NAME_WIDTH),
            Style::new().fg(palette::text()),
        ),
        Span::styled(fit(&state, STATE_WIDTH), Style::new().fg(color)),
        Span::styled(
            fit(&machine.vcpus().to_string(), CPU_WIDTH),
            Style::new().fg(palette::text()),
        ),
        Span::styled(
            fit(&memory(machine.memory_kib()), MEMORY_WIDTH),
            Style::new().fg(palette::text()),
        ),
        Span::styled(
            clean(&flags.join(" · "), 40),
            Style::new().fg(palette::muted()),
        ),
    ])
}

fn state(state: DomainState) -> (String, Color) {
    let color = match state {
        DomainState::Running => palette::good(),
        DomainState::Paused | DomainState::PmSuspended | DomainState::Blocked => palette::warn(),
        DomainState::Crashed => palette::bad(),
        DomainState::ShuttingDown => palette::accent(),
        DomainState::ShutOff | DomainState::Unknown => palette::muted(),
    };
    let key = format!("state_{}", state.key());
    (t!(key.as_str()).into_owned(), color)
}

/// A row of the list: the chosen one is marked.
fn row(line: Line<'static>, chosen: bool) -> Line<'static> {
    if chosen {
        line.style(
            Style::new()
                .bg(palette::surface())
                .add_modifier(Modifier::BOLD),
        )
    } else {
        line
    }
}
