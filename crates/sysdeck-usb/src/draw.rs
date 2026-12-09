//! Drawing the USB & Thunderbolt panel: USB devices (with USBGuard status) and Thunderbolt / USB4
//! peripherals, with detailed attributes below.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{
    backend::Trouble,
    model::{
        BoltDevice, BoltState, BoltStatus, GuardTarget, Snapshot, UsbDevice, UsbGuardState, clean,
    },
    panel::{Row, UsbPanel},
};

mod detail;

const PORT_W: usize = 10;
const NAME_W: usize = 30;
const DETAIL_ROWS: u16 = 11;

pub fn draw(panel: &mut UsbPanel, frame: &mut Frame, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(palette::muted()))
        .title(format!(" {} ", t!("title")));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [list, detail_area, foot] = Layout::vertical([
        Constraint::Min(4),
        Constraint::Length(DETAIL_ROWS),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(Paragraph::new(footer(panel)), foot);
    if let Some(trouble) = &panel.trouble {
        let text = Line::styled(trouble_text(trouble), Style::new().fg(palette::muted()));
        return frame.render_widget(Paragraph::new(text), list);
    }
    let Some(snapshot) = &panel.snapshot else {
        let text = Line::styled(
            t!("loading").into_owned(),
            Style::new().fg(palette::muted()),
        );
        return frame.render_widget(Paragraph::new(text), list);
    };
    let (lines, at, row_lines) = build_lines(panel, snapshot);
    panel.scroll.reveal(at, usize::from(list.height));
    let cursor = panel.cursor();
    panel
        .scroll
        .show_rows(frame, list, lines, &row_lines, cursor);
    if let Some(row) = panel.current() {
        let sep = Block::default()
            .borders(Borders::TOP)
            .border_style(Style::new().fg(palette::muted()));
        let inner = sep.inner(detail_area);
        frame.render_widget(sep, detail_area);
        frame.render_widget(Paragraph::new(detail::describe(row)), inner);
    }
}

fn footer(panel: &UsbPanel) -> Line<'static> {
    match &panel.notice {
        Some((text, ok)) => {
            let color = if *ok { palette::good() } else { palette::bad() };
            Line::styled(clean(text), Style::new().fg(color))
        }
        None => Line::styled(
            t!("keys_line").into_owned(),
            Style::new().fg(palette::muted()),
        ),
    }
}

/// The lines of the list, the line of the cursor and the line each row is on.
fn build_lines(panel: &UsbPanel, snapshot: &Snapshot) -> (Vec<Line<'static>>, usize, Vec<usize>) {
    let rows = panel.rows();
    let cursor = panel.cursor();
    let guard_note = match snapshot.usbguard {
        UsbGuardState::Absent => t!("guard_absent"),
        UsbGuardState::Locked => t!("guard_locked"),
        UsbGuardState::Active => t!("guard_active"),
    };
    let mut lines = vec![header_line(
        &format!("{} ({})", t!("usb_header"), snapshot.usb.len()),
        &guard_note,
    )];
    let mut at = 0;
    let mut row_lines = vec![];
    let mut bolt_headed = false;
    for (i, row) in rows.iter().enumerate() {
        if matches!(row, Row::Bolt(_)) && !bolt_headed {
            bolt_headed = true;
            lines.push(Line::default());
            lines.push(bolt_header(&snapshot.bolt));
        }
        if i == cursor {
            at = lines.len();
        }
        let line = match row {
            Row::Usb(d) => usb_line(d),
            Row::Bolt(b) => bolt_line(b),
        };
        row_lines.push(lines.len());
        lines.push(if i == cursor {
            line.style(Style::new().add_modifier(Modifier::REVERSED))
        } else {
            line
        });
    }
    if !bolt_headed {
        lines.push(Line::default());
        lines.push(bolt_header(&snapshot.bolt));
        let note = match &snapshot.bolt {
            BoltState::Absent => t!("bolt_absent"),
            BoltState::Active { .. } => t!("bolt_empty"),
        };
        lines.push(Line::styled(
            format!("   {note}"),
            Style::new().fg(palette::muted()),
        ));
    }
    (lines, at, row_lines)
}

fn header_line(title: &str, note: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!(" {title}  "),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!("— {note}"), Style::new().fg(palette::muted())),
    ])
}

fn bolt_header(bolt: &BoltState) -> Line<'static> {
    match bolt {
        BoltState::Absent => header_line(&t!("bolt_header"), ""),
        BoltState::Active {
            security_level,
            iommu,
            devices,
            ..
        } => {
            let mut spans = vec![Span::styled(
                format!(" {} ({})  ", t!("bolt_header"), devices.len()),
                Style::new()
                    .fg(palette::accent())
                    .add_modifier(Modifier::BOLD),
            )];
            if !security_level.is_empty() {
                spans.push(Span::styled(
                    format!("— {}", t!("bolt_level", level = security_level)),
                    Style::new().fg(palette::muted()),
                ));
            }
            match iommu {
                Some(true) => spans.push(badge(&t!("iommu_on"), palette::good())),
                Some(false) => spans.push(badge(&t!("iommu_off"), palette::warn())),
                None => {}
            }
            Line::from(spans)
        }
    }
}

fn pad(text: &str, width: usize) -> String {
    let mut out: String = text.chars().take(width).collect();
    out.extend(std::iter::repeat_n(
        ' ',
        width.saturating_sub(out.chars().count()),
    ));
    out
}

fn usb_line(d: &UsbDevice) -> Line<'static> {
    let mut spans = vec![
        Span::styled(
            format!("   {}", pad(&d.port, PORT_W)),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(
            format!("{:<11}", d.usb_id()),
            Style::new().fg(palette::accent()),
        ),
        Span::styled(
            pad(&d.display_name(), NAME_W),
            Style::new().fg(palette::text()),
        ),
        Span::styled(
            format!("{:>10} ", detail::format_speed(&d.speed_mbps)),
            Style::new().fg(palette::muted()),
        ),
    ];
    for cls in d.classes.iter().take(2) {
        spans.push(badge(&t!(cls.i18n_key()), palette::muted()));
    }
    let (state_txt, color) = match d.guard_target {
        Some(GuardTarget::Allow) => (t!("authorized"), palette::good()),
        Some(GuardTarget::Block) => (t!("blocked"), palette::warn()),
        Some(GuardTarget::Reject) => (t!("rejected"), palette::bad()),
        None if d.authorized => (t!("authorized"), palette::good()),
        None => (t!("unauthorized"), palette::warn()),
    };
    spans.push(badge(&state_txt, color));
    Line::from(spans)
}

fn bolt_line(b: &BoltDevice) -> Line<'static> {
    let short_uid: String = b.uid.chars().take(8).collect();
    let mut spans = vec![
        Span::styled(
            format!("   {}", pad(&short_uid, PORT_W)),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(
            format!("TB{:<9}", b.generation.max(1)),
            Style::new().fg(palette::accent()),
        ),
        Span::styled(
            pad(&b.display_name(), NAME_W),
            Style::new().fg(palette::text()),
        ),
    ];
    if b.is_host {
        spans.push(badge(&t!("tb_host"), palette::muted()));
    }
    if b.stored {
        spans.push(badge(&t!("tb_stored"), palette::accent()));
    }
    let col = match b.status {
        BoltStatus::Authorized => palette::good(),
        BoltStatus::Connected | BoltStatus::Connecting | BoltStatus::Authorizing => palette::warn(),
        BoltStatus::AuthError => palette::bad(),
        BoltStatus::Disconnected | BoltStatus::Unknown => palette::muted(),
    };
    spans.push(badge(&detail::bolt_status_word(b.status), col));
    Line::from(spans)
}

fn badge(text: &str, color: ratatui::style::Color) -> Span<'static> {
    Span::styled(format!(" [{text}]"), Style::new().fg(color))
}

pub(crate) fn trouble_text(trouble: &Trouble) -> String {
    match trouble {
        Trouble::Other(err) => t!("failed", error = clean(err)).into_owned(),
    }
}
