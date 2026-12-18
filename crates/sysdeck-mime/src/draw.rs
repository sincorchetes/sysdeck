//! Drawing the panel: the filter and the file, the types by category, and a line for the last
//! write. The box of the picker is in [`crate::picker_draw`].

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{
    load::Row,
    panel::MimePanel,
    picker_draw,
    text::{MOST, clean, fit},
};

const NAME_WIDTH: usize = 36;
const APP_WIDTH: usize = 28;

pub fn draw(panel: &mut MimePanel, frame: &mut Frame, area: Rect) {
    let [head, body, foot] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(header(panel)), head);
    let (lines, places) = lines(panel);
    let at = places.get(panel.cursor).copied().unwrap_or(0);
    panel.scroll.reveal(at, usize::from(body.height));
    panel
        .scroll
        .show_rows(frame, body, lines, &places, panel.cursor);
    frame.render_widget(Paragraph::new(footer(panel)), foot);
    if let Some(picker) = &panel.picker {
        picker_draw::draw(picker, frame, area);
    }
}

fn header(panel: &MimePanel) -> Vec<Line<'static>> {
    let filter = if panel.typing {
        Line::styled(
            format!(" /{}\u{2588}", clean(&panel.draft, MOST)),
            Style::new().fg(palette::accent()),
        )
    } else if panel.filter.is_empty() {
        Line::styled(
            format!(" {}", t!("filter_hint")),
            Style::new().fg(palette::muted()),
        )
    } else {
        Line::styled(
            format!(" {}", t!("filter_on", text = clean(&panel.filter, MOST))),
            Style::new().fg(palette::accent()),
        )
    };
    let file = panel.dirs.as_ref().map_or_else(String::new, |dirs| {
        clean(&dirs.user_file().display().to_string(), MOST)
    });
    let legend = Line::styled(
        format!(" {file} \u{b7} {}", t!("legend")),
        Style::new().fg(palette::muted()),
    );
    vec![filter, legend, Line::raw("")]
}

/// A line of muted text, for what stands in place of the list.
fn said(text: impl std::fmt::Display) -> (Vec<Line<'static>>, Vec<usize>) {
    let line = Line::styled(format!(" {text}"), Style::new().fg(palette::muted()));
    (vec![line], vec![])
}

/// The lines of the list, with a heading where a category starts, and the line of each row.
fn lines(panel: &MimePanel) -> (Vec<Line<'static>>, Vec<usize>) {
    if panel.dirs.is_none() {
        return said(t!("no_home"));
    }
    let Some(now) = &panel.now else {
        return said(t!("reading"));
    };
    let loaded = match now {
        Ok(loaded) => loaded,
        Err(unusable) => {
            let (path, why) = (clean(&unusable.path, MOST), clean(&unusable.why, MOST));
            return said(t!("unusable", path = path, why = why));
        }
    };
    if panel.visible.is_empty() {
        return said(t!("none"));
    }
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut places = Vec::new();
    let mut category = "";
    for (place, &at) in panel.visible.iter().enumerate() {
        let row = &loaded.rows[at];
        let this = row.name.split('/').next().unwrap_or_default();
        if this != category {
            category = this;
            lines.push(heading(category));
        }
        places.push(lines.len());
        lines.push(row_line(row, place == panel.cursor));
    }
    (lines, places)
}

fn heading(category: &str) -> Line<'static> {
    Line::styled(
        format!(" {}", clean(category, NAME_WIDTH).to_uppercase()),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )
}

fn row_line(row: &Row, chosen: bool) -> Line<'static> {
    let app = match (&row.default, row.explicit) {
        (None, _) => format!("{:<width$}", "-", width = APP_WIDTH),
        (Some(name), true) => fit(name, APP_WIDTH),
        (Some(name), false) => fit(&format!("{} ~", clean(name, APP_WIDTH - 2)), APP_WIDTH),
    };
    let app_color = match (&row.default, row.explicit) {
        (None, _) => palette::muted(),
        (Some(_), true) => palette::good(),
        (Some(_), false) => palette::warn(),
    };
    let mut line = Line::from(vec![
        Span::styled(
            format!("   {} ", fit(&row.name, NAME_WIDTH)),
            Style::new().fg(palette::text()),
        ),
        Span::styled(format!("{app} "), Style::new().fg(app_color)),
        Span::styled(
            clean(&row.description, MOST),
            Style::new().fg(palette::muted()),
        ),
    ]);
    if chosen {
        line = line.style(
            Style::new()
                .bg(palette::surface())
                .add_modifier(Modifier::BOLD),
        );
    }
    line
}

fn footer(panel: &MimePanel) -> Line<'static> {
    match &panel.notice {
        Some((text, true)) => Line::styled(format!(" {text}"), Style::new().fg(palette::good())),
        Some((text, false)) => Line::styled(format!(" {text}"), Style::new().fg(palette::bad())),
        None => Line::raw(""),
    }
}

#[cfg(test)]
mod tests;
