//! Drawing the Disks panel: physical drives, partitions, unlocked LUKS volumes and free gaps in a
//! tree, with mounted usage bars and SMART health details below.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block as UiBlock, Borders, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::{human_bytes, palette};

use crate::{
    model::{Block, Drive, Gap, Snapshot, Space, clean},
    panel::{DisksPanel, Row},
    storage::Trouble,
};

mod detail;

const NAME_W: usize = 24;
const DETAIL_ROWS: u16 = 12;

pub fn draw(panel: &mut DisksPanel, frame: &mut Frame, area: Rect) {
    let block = UiBlock::default()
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
        let sep = UiBlock::default()
            .borders(Borders::TOP)
            .border_style(Style::new().fg(palette::muted()));
        let inner = sep.inner(detail_area);
        frame.render_widget(sep, detail_area);
        frame.render_widget(Paragraph::new(detail::describe(row)), inner);
    }
}

fn footer(panel: &DisksPanel) -> Line<'static> {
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
fn build_lines(panel: &DisksPanel, snapshot: &Snapshot) -> (Vec<Line<'static>>, usize, Vec<usize>) {
    let rows = panel.rows();
    let cursor = panel.cursor();
    let mut lines = vec![Line::styled(
        format!(" {} ({})", t!("drives_header"), snapshot.drives.len()),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )];
    let mut at = 0;
    let mut row_lines = vec![];
    for (i, row) in rows.iter().enumerate() {
        if i == cursor {
            at = lines.len();
        }
        let line = match row {
            Row::Drive(d) => drive_line(d),
            Row::Block { block, depth } => block_line(block, *depth),
            Row::Gap { gap, depth } => gap_line(gap, *depth),
        };
        row_lines.push(lines.len());
        lines.push(if i == cursor {
            line.style(Style::new().add_modifier(Modifier::REVERSED))
        } else {
            line
        });
    }
    (lines, at, row_lines)
}

fn pad(text: &str, width: usize) -> String {
    let mut out: String = text.chars().take(width).collect();
    out.extend(std::iter::repeat_n(
        ' ',
        width.saturating_sub(out.chars().count()),
    ));
    out
}

fn drive_line(drive: &Drive) -> Line<'static> {
    let title = if drive.model.is_empty() {
        drive.object_path.rsplit('/').next().unwrap_or("drive")
    } else {
        &drive.model
    };
    let mut spans = vec![
        Span::styled(
            format!(" ● {}", pad(title, NAME_W)),
            Style::new()
                .fg(palette::text())
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{:>10}  ", human_bytes(drive.size)),
            Style::new().fg(palette::muted()),
        ),
    ];
    if !drive.bus.is_empty() {
        spans.push(Span::styled(
            format!("{} ", drive.bus),
            Style::new().fg(palette::muted()),
        ));
    }
    if drive.removable {
        spans.push(badge(&t!("removable"), palette::accent()));
    }
    if let Some(smart) = &drive.smart {
        let (txt, col) = if smart.failing {
            (t!("smart_fail"), palette::bad())
        } else {
            (t!("smart_ok"), palette::good())
        };
        spans.push(badge(&txt, col));
    }
    Line::from(spans)
}

fn block_line(block: &Block, depth: usize) -> Line<'static> {
    let indent = "  ".repeat(depth.saturating_add(1));
    let name = pad(&format!("{indent}{}", block.short_name()), NAME_W + 3);
    let kind = if let Some(tbl) = &block.table_type {
        tbl.to_uppercase()
    } else if !block.id_type.is_empty() {
        block.id_type.clone()
    } else {
        "—".into()
    };
    let mut spans = vec![
        Span::styled(name, Style::new().fg(palette::text())),
        Span::styled(
            format!("{:>10}  ", human_bytes(block.size)),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(pad(&kind, 12), Style::new().fg(palette::text())),
    ];
    if !block.label.is_empty() {
        spans.push(Span::styled(
            format!("{}  ", block.label),
            Style::new().fg(palette::accent()),
        ));
    }
    if let Some(sp) = block.space {
        spans.push(Span::styled(
            format!("{}  ", usage_bar(sp)),
            Style::new().fg(bar_color(sp)),
        ));
    }
    if let Some(m) = block.mounts.first() {
        spans.push(badge(&format!("{}: {m}", t!("mounted")), palette::good()));
    }
    if block.swap_active {
        spans.push(badge(&t!("swap_on"), palette::good()));
    } else if block.has_swap {
        spans.push(badge(&t!("swap_off"), palette::muted()));
    }
    if block.is_encrypted {
        let (k, c) = if block.cleartext.is_some() {
            ("luks_open", palette::good())
        } else {
            ("luks_locked", palette::warn())
        };
        spans.push(badge(&t!(k), c));
    }
    if block.read_only {
        spans.push(badge(&t!("read_only"), palette::muted()));
    }
    Line::from(spans)
}

fn gap_line(gap: &Gap, depth: usize) -> Line<'static> {
    let indent = "  ".repeat(depth.saturating_add(1));
    let name = pad(&format!("{indent}+ {}", t!("free_space")), NAME_W + 3);
    Line::from(vec![
        Span::styled(name, Style::new().fg(palette::muted())),
        Span::styled(
            format!("{:>10}  ", human_bytes(gap.size)),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(
            t!("unallocated").into_owned(),
            Style::new().fg(palette::muted()),
        ),
    ])
}

fn badge(text: &str, color: ratatui::style::Color) -> Span<'static> {
    Span::styled(format!(" [{text}]"), Style::new().fg(color))
}

fn usage_bar(space: Space) -> String {
    let pct = space.percent_used();
    let filled = usize::from(pct) * 8 / 100;
    let bar: String = (0..8).map(|i| if i < filled { '█' } else { '░' }).collect();
    format!("[{bar}] {pct:>2}%")
}

fn bar_color(space: Space) -> ratatui::style::Color {
    match space.percent_used() {
        90..=u8::MAX => palette::bad(),
        75..=89 => palette::warn(),
        _ => palette::good(),
    }
}

pub(crate) fn trouble_text(trouble: &Trouble) -> String {
    match trouble {
        Trouble::NoService => t!("no_service").into_owned(),
        Trouble::Other(err) => t!("failed", error = clean(err)).into_owned(),
    }
}
