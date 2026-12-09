//! Drawing the Containers panel: engine header (with `[rootless]` or `[ROOTFUL]` warning badge),
//! containers, local images, detail pane, and the scrollable sanitized log viewer modal.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::{Backdrop, Scroll, human_bytes, palette};

use crate::{
    backend::Trouble,
    model::{Container, ContainerState, EngineInfo, Image, Snapshot, clean},
    panel::{ContainersPanel, Row},
};

mod detail;

const NAME_W: usize = 24;
const IMG_W: usize = 28;
const DETAIL_ROWS: u16 = 10;

pub fn draw(panel: &mut ContainersPanel, frame: &mut Frame, area: Rect) {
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
        frame.render_widget(Paragraph::new(detail::describe(snapshot, row)), inner);
    }
}

pub fn draw_logs_modal(
    name: &str,
    lines: &[String],
    scroll: &mut Scroll,
    frame: &mut Frame,
    area: Rect,
) {
    let width = area.width.saturating_sub(6).clamp(24, 108).min(area.width);
    let height = area.height.saturating_sub(4).clamp(8, 28).min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let title = t!("logs_title", name = clean(name), count = lines.len());
    let block = Block::bordered()
        .title(format!(" {title} "))
        .border_style(Style::new().fg(palette::accent()));
    let inner = block.inner(rect);
    frame.render_widget(Backdrop, rect);
    frame.render_widget(block, rect);
    let rendered: Vec<Line<'static>> = if lines.is_empty() {
        vec![Line::styled(
            t!("logs_empty").into_owned(),
            Style::new().fg(palette::muted()),
        )]
    } else {
        lines
            .iter()
            .map(|l| Line::styled(clean(l), Style::new().fg(palette::text())))
            .collect()
    };
    scroll.show(frame, inner, rendered);
}

fn footer(panel: &ContainersPanel) -> Line<'static> {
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
fn build_lines(
    panel: &ContainersPanel,
    snapshot: &Snapshot,
) -> (Vec<Line<'static>>, usize, Vec<usize>) {
    let rows = panel.rows();
    let cursor = panel.cursor();
    let mut lines = vec![engine_header(
        &snapshot.info,
        snapshot.containers.len(),
        snapshot.engines.len(),
    )];
    if snapshot.containers.is_empty() {
        lines.push(Line::styled(
            t!("no_containers").into_owned(),
            Style::new().fg(palette::muted()),
        ));
    }
    let mut at = 0;
    let mut row_lines = vec![];
    let mut images_headed = false;
    for (i, row) in rows.iter().enumerate() {
        if matches!(row, Row::Image(_)) && !images_headed {
            images_headed = true;
            lines.push(Line::default());
            lines.push(images_header(snapshot.images.len()));
        }
        if i == cursor {
            at = lines.len();
        }
        let line = match row {
            Row::Container(c) => container_line(snapshot.info.selinux, c),
            Row::Image(img) => image_line(snapshot, img),
        };
        row_lines.push(lines.len());
        lines.push(if i == cursor {
            line.style(Style::new().add_modifier(Modifier::REVERSED))
        } else {
            line
        });
    }
    if !images_headed {
        lines.push(Line::default());
        lines.push(images_header(snapshot.images.len()));
        lines.push(Line::styled(
            t!("no_images").into_owned(),
            Style::new().fg(palette::muted()),
        ));
    }
    (lines, at, row_lines)
}

fn images_header(count: usize) -> Line<'static> {
    Line::styled(
        format!(" {} ({count})", t!("images_header")),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )
}

fn engine_header(info: &EngineInfo, count: usize, engine_count: usize) -> Line<'static> {
    let mut spans = vec![
        Span::styled(
            format!(" {} ({count})  ", t!("containers_header")),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{} {} ", info.endpoint.kind.name(), info.version),
            Style::new().fg(palette::muted()),
        ),
    ];
    if info.is_rootless() {
        spans.push(badge(&t!("rootless_tag"), palette::good()));
    } else {
        spans.push(badge(&t!("rootful_tag"), palette::bad()));
    }
    if info.selinux {
        spans.push(badge("SELinux", palette::accent()));
    }
    if engine_count > 1 {
        spans.push(badge(&format!("{engine_count} sockets"), palette::accent()));
    }
    Line::from(spans)
}

fn pad(text: &str, width: usize) -> String {
    let mut out: String = text.chars().take(width).collect();
    out.extend(std::iter::repeat_n(
        ' ',
        width.saturating_sub(out.chars().count()),
    ));
    out
}

fn container_line(selinux: bool, c: &Container) -> Line<'static> {
    let (tag, col) = match &c.state {
        ContainerState::Running => (t!("state_running").into_owned(), palette::good()),
        ContainerState::Paused => (t!("state_paused").into_owned(), palette::warn()),
        ContainerState::Exited => (t!("state_exited").into_owned(), palette::muted()),
        ContainerState::Created => (t!("state_created").into_owned(), palette::accent()),
        ContainerState::Other(s) => (s.clone(), palette::muted()),
    };
    let mut spans = vec![
        Span::styled(
            format!("   {}", pad(&c.display_name(), NAME_W)),
            Style::new().fg(palette::text()),
        ),
        Span::styled(pad(&c.image, IMG_W), Style::new().fg(palette::muted())),
        Span::styled(pad(&c.short_id(), 14), Style::new().fg(palette::muted())),
        badge(&tag, col),
    ];
    if selinux && c.unlabeled_binds > 0 {
        spans.push(badge(&t!("selinux_no_z"), palette::warn()));
    }
    Line::from(spans)
}

fn image_line(snap: &Snapshot, img: &Image) -> Line<'static> {
    let (tag, col) = if snap.image_used_by_any(img) {
        (t!("in_use_tag"), palette::accent())
    } else {
        (t!("unused_tag"), palette::muted())
    };
    Line::from(vec![
        Span::styled(
            format!("   {}", pad(&img.primary_tag(), NAME_W + IMG_W)),
            Style::new().fg(palette::text()),
        ),
        Span::styled(pad(&img.short_id(), 14), Style::new().fg(palette::muted())),
        Span::styled(
            pad(&human_bytes(img.size), 10),
            Style::new().fg(palette::muted()),
        ),
        badge(&tag, col),
    ])
}

fn badge(text: &str, color: ratatui::style::Color) -> Span<'static> {
    Span::styled(format!(" [{text}]"), Style::new().fg(color))
}

pub(crate) fn trouble_text(trouble: &Trouble) -> String {
    match trouble {
        Trouble::NoSocket => t!("no_socket").into_owned(),
        Trouble::Other(err) => t!("failed", error = clean(err)).into_owned(),
    }
}
