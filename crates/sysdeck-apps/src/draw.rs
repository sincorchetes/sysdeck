//! Drawing the Apps panel: running `app-sysdeck-*.service` transient units, custom and pinned
//! favorites, searchable XDG `.desktop` catalog, and detailed metadata below.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};
use rust_i18n::t;
use sysdeck_core::favorite_app::FavoriteApp;
use sysdeck_panel::palette;

use crate::{
    backend::Trouble,
    model::{DesktopApp, RunningUnit, Snapshot, clean},
    panel::{AppsPanel, Row},
};

mod detail;
mod launcher;

const NAME_W: usize = 30;
const CMD_W: usize = 32;
const DETAIL_ROWS: u16 = 9;

pub fn draw(panel: &mut AppsPanel, frame: &mut Frame, area: Rect) {
    if panel.compact {
        return launcher::draw(panel, frame, area);
    }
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
    panel.list_area = list;
    panel.row_lines = row_lines;
    panel.scroll.reveal(at, usize::from(list.height));
    panel.scroll.show(frame, list, lines);
    if let Some(row) = panel.current() {
        let sep = Block::default()
            .borders(Borders::TOP)
            .border_style(Style::new().fg(palette::muted()));
        let inner = sep.inner(detail_area);
        frame.render_widget(sep, detail_area);
        frame.render_widget(Paragraph::new(detail::describe(row)), inner);
    }
}

fn footer(panel: &AppsPanel) -> Line<'static> {
    footer_notice(panel).unwrap_or_else(|| {
        Line::styled(
            t!("keys_line").into_owned(),
            Style::new().fg(palette::muted()),
        )
    })
}

/// What the last action said, in green or red.
fn footer_notice(panel: &AppsPanel) -> Option<Line<'static>> {
    let (text, ok) = panel.notice.as_ref()?;
    let color = if *ok { palette::good() } else { palette::bad() };
    Some(Line::styled(clean(text), Style::new().fg(color)))
}

/// The lines of the list, the line of the cursor, and the line each row is on.
fn build_lines(panel: &AppsPanel, snapshot: &Snapshot) -> (Vec<Line<'static>>, usize, Vec<usize>) {
    let rows = panel.rows();
    let cursor = panel.cursor();
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut row_lines = Vec::with_capacity(rows.len());
    let mut at = 0;
    let (mut run_h, mut fav_h, mut cat_h) = (false, false, false);
    let fav_total = snapshot.custom_favorites.len() + snapshot.pinned_catalog_apps().len();

    if fav_total == 0 && snapshot.running.is_empty() {
        fav_h = true;
        lines.push(section_line(
            &t!("favorites_header"),
            0,
            &panel.filter,
            false,
        ));
        lines.push(Line::styled(
            t!("no_favorites").into_owned(),
            Style::new().fg(palette::muted()),
        ));
    }

    for (i, row) in rows.iter().enumerate() {
        match row {
            Row::Running(_) if !run_h => {
                run_h = true;
                lines.push(section_line(
                    &t!("running_header"),
                    snapshot.running.len(),
                    "",
                    false,
                ));
            }
            Row::CustomFav(_) | Row::PinnedFav(_) if !fav_h => {
                if !lines.is_empty() {
                    lines.push(Line::default());
                }
                fav_h = true;
                lines.push(section_line(&t!("favorites_header"), fav_total, "", false));
            }
            Row::Catalog(_) if !cat_h => {
                if !fav_h {
                    if !lines.is_empty() {
                        lines.push(Line::default());
                    }
                    fav_h = true;
                    lines.push(section_line(&t!("favorites_header"), 0, "", false));
                    lines.push(Line::styled(
                        t!("no_favorites").into_owned(),
                        Style::new().fg(palette::muted()),
                    ));
                }
                lines.push(Line::default());
                cat_h = true;
                let count = rows.iter().filter(|r| matches!(r, Row::Catalog(_))).count();
                lines.push(section_line(
                    &t!("catalog_header"),
                    count,
                    &panel.filter,
                    true,
                ));
            }
            _ => {}
        }
        row_lines.push(lines.len());
        if i == cursor {
            at = lines.len();
        }
        let line = match row {
            Row::Running(u) => running_line(u),
            Row::CustomFav(f) => custom_fav_line(f),
            Row::PinnedFav(a) => desktop_line(a, true, true),
            Row::Catalog(a) => desktop_line(a, false, snapshot.is_pinned(&a.desktop_id)),
        };
        lines.push(if i == cursor {
            line.style(Style::new().add_modifier(Modifier::REVERSED))
        } else {
            line
        });
    }
    if !cat_h {
        lines.push(Line::default());
        lines.push(section_line(&t!("catalog_header"), 0, &panel.filter, true));
        lines.push(Line::styled(
            t!("no_apps").into_owned(),
            Style::new().fg(palette::muted()),
        ));
    }
    (lines, at, row_lines)
}

fn section_line(title: &str, count: usize, filter: &str, show_filter: bool) -> Line<'static> {
    let mut spans = vec![Span::styled(
        format!(" {title} ({count})"),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )];
    if show_filter && !filter.is_empty() {
        spans.push(badge(&t!("filter_tag", q = clean(filter)), palette::warn()));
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

/// `text` in `width` characters. A text that is too long loses its beginning, not its end,
/// which is where a unit name keeps the process and the counter that tell units apart.
fn pad_tail(text: &str, width: usize) -> String {
    let length = text.chars().count();
    if length <= width {
        return pad(text, width);
    }
    let tail: String = text.chars().skip(length - (width - 1)).collect();
    format!("\u{2026}{tail}")
}

fn running_line(u: &RunningUnit) -> Line<'static> {
    let col = if u.is_failed() {
        palette::bad()
    } else {
        palette::good()
    };
    let label = if u.description.is_empty() {
        &u.unit
    } else {
        &u.description
    };
    Line::from(vec![
        Span::styled(
            format!("   {}", pad(label, NAME_W)),
            Style::new().fg(palette::text()),
        ),
        Span::styled(
            pad_tail(u.short_name(), CMD_W),
            Style::new().fg(palette::muted()),
        ),
        badge(&format!("{} ({})", u.active_state, u.sub_state), col),
    ])
}

fn custom_fav_line(f: &FavoriteApp) -> Line<'static> {
    let mut spans = vec![
        Span::styled(" ★ ", Style::new().fg(palette::warn())),
        Span::styled(pad(&f.name, NAME_W), Style::new().fg(palette::text())),
        Span::styled(
            pad(&f.command_display(), CMD_W),
            Style::new().fg(palette::muted()),
        ),
        badge(&t!("custom_tag"), palette::accent()),
    ];
    if f.terminal {
        spans.push(badge(&t!("terminal_tag"), palette::warn()));
    }
    Line::from(spans)
}

fn desktop_line(a: &DesktopApp, star: bool, pinned: bool) -> Line<'static> {
    let prefix = if star { " ★ " } else { "   " };
    let p_col = if star {
        palette::warn()
    } else {
        palette::text()
    };
    let mut spans = vec![
        Span::styled(prefix, Style::new().fg(p_col)),
        Span::styled(pad(&a.name, NAME_W), Style::new().fg(palette::text())),
        Span::styled(
            pad(&a.command_display(), CMD_W),
            Style::new().fg(palette::muted()),
        ),
    ];
    if !star && pinned {
        spans.push(badge(&t!("pinned_tag"), palette::good()));
    }
    if a.terminal {
        spans.push(badge(&t!("terminal_tag"), palette::warn()));
    }
    Line::from(spans)
}

fn badge(text: &str, color: ratatui::style::Color) -> Span<'static> {
    Span::styled(format!(" [{text}]"), Style::new().fg(color))
}

pub(crate) fn trouble_text(trouble: &Trouble) -> String {
    match trouble {
        Trouble::NoSessionBus => t!("no_session_bus").into_owned(),
        Trouble::Other(err) => t!("failed", error = clean(err)).into_owned(),
    }
}
