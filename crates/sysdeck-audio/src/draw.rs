//! Drawing the Audio panel: outputs, inputs, applications and cards, each with its volume.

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
    model::{Card, Device, MAX_PERCENT, Stream, percent},
    panel::{AudioPanel, Row},
    sound::Trouble,
};

mod bar;

use bar::bar;

/// The width of the label column; the rest of the line is the bar and the state.
const LABEL: usize = 46;

pub fn draw(panel: &mut AudioPanel, frame: &mut Frame, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(palette::muted()))
        .title(format!(" {} ", header(panel)));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [body, foot] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(inner);
    frame.render_widget(Paragraph::new(footer(panel)), foot);
    if let Some(trouble) = &panel.trouble {
        let text = Line::styled(trouble_text(trouble), Style::new().fg(palette::muted()));
        return frame.render_widget(Paragraph::new(text), body);
    }
    if panel.snapshot.is_none() {
        let text = Line::styled(
            t!("loading").into_owned(),
            Style::new().fg(palette::muted()),
        );
        return frame.render_widget(Paragraph::new(text), body);
    }
    let (lines, at, row_lines) = lines(panel);
    panel.scroll.reveal(at, usize::from(body.height));
    let cursor = panel.cursor();
    panel
        .scroll
        .show_rows(frame, body, lines, &row_lines, cursor);
}

fn header(panel: &AudioPanel) -> String {
    match panel.snapshot.as_ref().map(|s| s.server.as_str()) {
        Some(server) if !server.is_empty() => format!("{} · {server}", t!("title")),
        _ => t!("title").into_owned(),
    }
}

/// What the line below the list says: the question, the last notice, or the short help.
fn footer(panel: &AudioPanel) -> Line<'static> {
    if let Some(pending) = &panel.pending {
        let text = format!("{} {}", pending.question, t!("yes_no"));
        return Line::styled(text, Style::new().fg(palette::warn()));
    }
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

/// Every line of the list, the line the cursor is on and the line each row is on.
fn lines(panel: &AudioPanel) -> (Vec<Line<'static>>, usize, Vec<usize>) {
    let rows = panel.rows();
    let cursor = panel.cursor();
    let mut lines = Vec::new();
    let mut at = 0;
    let mut row_lines = Vec::new();
    let mut group = None;
    for (n, row) in rows.iter().enumerate() {
        let name = section(row);
        if group != Some(name) {
            group = Some(name);
            if !lines.is_empty() {
                lines.push(Line::default());
            }
            lines.push(Line::styled(
                format!(" {}", t!(name)),
                Style::new()
                    .fg(palette::accent())
                    .add_modifier(Modifier::BOLD),
            ));
        }
        if n == cursor {
            at = lines.len();
        }
        row_lines.push(lines.len());
        lines.push(line(row, n == cursor));
    }
    if rows.is_empty() {
        lines.push(Line::styled(
            t!("nothing").into_owned(),
            Style::new().fg(palette::muted()),
        ));
    }
    (lines, at, row_lines)
}

fn section(row: &Row<'_>) -> &'static str {
    match row {
        Row::Device(d) if d.output => "outputs",
        Row::Device(_) => "inputs",
        Row::Stream(_) => "applications",
        Row::Card(_) => "cards",
    }
}

fn line(row: &Row<'_>, selected: bool) -> Line<'static> {
    let spans = match row {
        Row::Device(d) => device(d),
        Row::Stream(s) => stream(s),
        Row::Card(c) => card(c),
    };
    let line = Line::from(spans);
    if selected {
        line.style(Style::new().add_modifier(Modifier::REVERSED))
    } else {
        line
    }
}

fn device(d: &Device) -> Vec<Span<'static>> {
    let mark = if d.default { "\u{25cf}" } else { " " };
    let mut label = d.label.clone();
    if let Some(port) = &d.port {
        label = format!("{label} · {port}");
    }
    volume_line(mark, &label, &d.volume, d.muted, None)
}

fn stream(s: &Stream) -> Vec<Span<'static>> {
    let label = if s.app.is_empty() || s.app == s.label {
        s.label.clone()
    } else {
        format!("{} · {}", s.app, s.label)
    };
    let state = s.corked.then(|| t!("paused").into_owned());
    volume_line(" ", &label, &s.volume, s.muted, state)
}

fn card(c: &Card) -> Vec<Span<'static>> {
    let active = c
        .profiles
        .iter()
        .find(|p| Some(&p.name) == c.active.as_ref())
        .map_or_else(|| t!("no_profile").into_owned(), |p| p.label.clone());
    vec![
        Span::raw(format!("   {}", pad(&c.label, LABEL))),
        Span::styled(
            t!("profile_is", profile = active).into_owned(),
            Style::new().fg(palette::text()),
        ),
    ]
}

fn volume_line(
    mark: &str,
    label: &str,
    volume: &[u32],
    muted: bool,
    extra: Option<String>,
) -> Vec<Span<'static>> {
    let level = percent(volume);
    let color = if muted {
        palette::muted()
    } else if level > 100 {
        palette::warn()
    } else {
        palette::accent()
    };
    let mut spans = vec![
        Span::styled(format!(" {mark} "), Style::new().fg(palette::good())),
        Span::raw(pad(label, LABEL)),
        Span::styled(bar(level, MAX_PERCENT), Style::new().fg(color)),
        Span::styled(format!(" {level:>3}%"), Style::new().fg(color)),
    ];
    if muted {
        spans.push(Span::styled(
            format!("  {}", t!("muted")),
            Style::new().fg(palette::bad()),
        ));
    }
    if let Some(extra) = extra {
        spans.push(Span::styled(
            format!("  {extra}"),
            Style::new().fg(palette::muted()),
        ));
    }
    spans
}

/// `text` cut or padded to `width` characters.
fn pad(text: &str, width: usize) -> String {
    let mut out: String = text.chars().take(width).collect();
    let missing = width.saturating_sub(out.chars().count());
    out.extend(std::iter::repeat_n(' ', missing));
    out
}

fn clean(text: &str) -> String {
    crate::model::clean(text)
}

pub(crate) fn trouble_text(trouble: &Trouble) -> String {
    match trouble {
        Trouble::NoServer => t!("no_server").into_owned(),
        Trouble::Other(error) => t!("failed", error = clean(error)).into_owned(),
    }
}
