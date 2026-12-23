//! Drawing the Files panel: the path above, three columns (the folder above, this folder and
//! a preview) and a line below.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::{Load, human_bytes, palette};

use crate::{
    model::{Entry, Kind, Listing, Preview, Sort, Target, age_text, mode_text},
    panel::{Areas, FilesPanel},
};

/// The width of the columns, in percent of the area: the folder above, this one, the preview.
const COLUMNS: [u16; 3] = [22, 43, 35];
const SIZE: usize = 10;
const AGE: usize = 5;

pub fn draw(panel: &mut FilesPanel, frame: &mut Frame, area: Rect) {
    let [head, body, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(header(panel)), head);
    let [above, here, there] = Layout::horizontal(COLUMNS.map(Constraint::Percentage)).areas(body);
    panel.areas = Areas { above, here, there };
    let rows = usize::from(here.height);
    frame.render_widget(Paragraph::new(above_lines(panel, rows)), above);
    panel.scroll.reveal(panel.cursor(), rows);
    let lines = here_lines(panel, usize::from(here.width));
    panel.scroll.show(frame, here, lines);
    frame.render_widget(Paragraph::new(preview_lines(panel, rows)), there);
    frame.render_widget(Paragraph::new(footer(panel)), foot);
    if let Some((_, form)) = &panel.typing {
        form.draw(frame, area);
    } else if let Some(dialog) = &panel.send {
        send(dialog, frame, area);
    } else if let Some(question) = &panel.work.confirm {
        confirm(question, frame, area);
    }
}

fn header(panel: &FilesPanel) -> Line<'static> {
    let mut parts = vec![format!(" {}", panel.folder.display())];
    let sort = match panel.sort {
        Sort::Name => t!("sort_name"),
        Sort::Size => t!("sort_size"),
        Sort::Modified => t!("sort_modified"),
    };
    parts.push(t!("header_sort", by = sort).into_owned());
    if !panel.work.marks.is_empty() {
        parts.push(t!("header_marked", count = panel.work.marks.len()).into_owned());
    }
    if let Some(register) = &panel.work.register {
        let count = register.count();
        parts.push(if register.cut {
            t!("header_cut", count = count).into_owned()
        } else {
            t!("header_copy", count = count).into_owned()
        });
    }
    if panel.in_trash() {
        parts.push(t!("header_trash").into_owned());
    }
    if panel.show_hidden {
        parts.push(t!("header_hidden").into_owned());
    }
    if !panel.filter.is_empty() {
        parts.push(t!("header_filter", text = panel.filter).into_owned());
    }
    Line::styled(
        sanitize(&parts.join("  \u{b7}  ")),
        Style::new().fg(palette::muted()),
    )
}

/// The folder above: what is in it, with the one this folder is in marked.
fn above_lines(panel: &FilesPanel, rows: usize) -> Vec<Line<'static>> {
    let name = panel
        .folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    let (skip, shown) = panel.above_view(rows);
    shown
        .into_iter()
        .skip(skip)
        .take(rows)
        .map(|e| entry_line(e, Some(&e.name) == name.as_ref(), false, 0))
        .collect()
}

/// The entries of this folder, one to a line.
fn here_lines(panel: &FilesPanel, width: usize) -> Vec<Line<'static>> {
    match &panel.entries {
        Load::Idle | Load::Loading => vec![muted(t!("loading").into_owned())],
        Load::Failed(reason) => vec![colored(
            t!("failed", error = reason).into_owned(),
            palette::bad(),
        )],
        Load::Ready(_) => {
            let entries = panel.visible();
            if entries.is_empty() {
                return vec![muted(t!("empty").into_owned())];
            }
            let cursor = panel.cursor();
            entries
                .into_iter()
                .enumerate()
                .map(|(at, e)| {
                    entry_line(e, at == cursor, panel.work.marks.contains(&e.name), width)
                })
                .collect()
        }
    }
}

fn muted(text: String) -> Line<'static> {
    colored(text, palette::muted())
}

fn colored(text: String, color: Color) -> Line<'static> {
    Line::styled(format!(" {}", sanitize(&text)), Style::new().fg(color))
}

/// One entry: its name in the color of its kind and, when there is room, its size and age.
fn entry_line(entry: &Entry, under_cursor: bool, marked: bool, width: usize) -> Line<'static> {
    let (mark, color) = match entry.kind {
        Kind::Dir => ("/", palette::accent()),
        Kind::Symlink(Target::Dir) => ("/", palette::accent()),
        Kind::Symlink(Target::Broken) => ("!", palette::bad()),
        Kind::Symlink(Target::File) => ("@", palette::warn()),
        Kind::Other => ("?", palette::warn()),
        Kind::File => ("", palette::text()),
    };
    let color = if entry.hidden() {
        palette::muted()
    } else {
        color
    };
    let name = format!("{}{}{mark}", if marked { "*" } else { " " }, entry.name);
    let mut spans = vec![Span::styled(
        fit(&name, width.saturating_sub(SIZE + AGE + 2).max(8)),
        Style::new().fg(color),
    )];
    if width > 0 {
        let size = if entry.kind == Kind::File {
            human_bytes(entry.size)
        } else {
            String::new()
        };
        let age = entry.age.map(age_text).unwrap_or_default();
        spans.push(Span::styled(
            format!("{size:>SIZE$} {age:>AGE$}"),
            Style::new().fg(palette::muted()),
        ));
    }
    let line = Line::from(spans);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

/// What is under the cursor: the folder it is, or the start of the file.
fn preview_lines(panel: &FilesPanel, rows: usize) -> Vec<Line<'static>> {
    if let Some(reason) = &panel.preview_error {
        return vec![colored(
            t!("preview_failed", error = reason).into_owned(),
            palette::bad(),
        )];
    }
    match &panel.preview {
        Preview::Nothing => vec![],
        Preview::Folder(listing) => folder_lines(listing, panel.show_hidden, rows),
        Preview::Text { lines, more } => {
            let mut shown: Vec<Line<'static>> = lines
                .iter()
                .take(rows)
                .map(|l| {
                    Line::styled(
                        format!(" {}", sanitize(l)),
                        Style::new().fg(palette::text()),
                    )
                })
                .collect();
            if *more && lines.len() <= rows {
                shown.push(muted(t!("preview_more").into_owned()));
            }
            shown
        }
        Preview::Binary(size) => vec![muted(
            t!("preview_binary", size = human_bytes(*size)).into_owned(),
        )],
        Preview::Special => vec![muted(t!("preview_special").into_owned())],
        Preview::Broken => vec![colored(t!("preview_broken").into_owned(), palette::bad())],
    }
}

fn folder_lines(listing: &Listing, show_hidden: bool, rows: usize) -> Vec<Line<'static>> {
    let shown: Vec<&Entry> = listing
        .entries
        .iter()
        .filter(|e| show_hidden || !e.hidden())
        .collect();
    if shown.is_empty() {
        return vec![muted(t!("empty").into_owned())];
    }
    let mut lines: Vec<Line<'static>> = shown
        .iter()
        .take(rows)
        .map(|e| entry_line(e, false, false, 0))
        .collect();
    if listing.truncated {
        lines.push(muted(
            t!("truncated", count = crate::model::MAX_ENTRIES).into_owned(),
        ));
    }
    lines
}

/// The line below: a notice, or what is known of the entry under the cursor.
fn footer(panel: &FilesPanel) -> Line<'static> {
    if let Some(notice) = &panel.notice {
        return colored(notice.clone(), palette::bad());
    }
    if let Some(info) = &panel.work.info {
        return colored(info.clone(), palette::good());
    }
    let Some(entry) = panel.current() else {
        return Line::raw("");
    };
    let count = panel.visible().len();
    let place = match &entry.origin {
        Some(origin) => t!("trash_from", path = origin.path, deleted = origin.deleted).into_owned(),
        None => mode_text(entry.mode),
    };
    let mut text = format!("{place}  {}/{count}", panel.cursor() + 1);
    if panel.listing().is_some_and(|l| l.truncated) {
        text.push_str(&format!(
            "  {}",
            t!("truncated", count = crate::model::MAX_ENTRIES)
        ));
    }
    Line::styled(
        format!(" {}", sanitize(&text)),
        Style::new().fg(palette::muted()),
    )
}

/// A text that might have come from the disk: control characters are replaced.
fn sanitize(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// `text` cut or padded to `width` characters, with a `…` where it was cut.
fn fit(text: &str, width: usize) -> String {
    let length = text.chars().count();
    if length < width {
        format!("{text}{}", " ".repeat(width - length))
    } else {
        let kept: String = text.chars().take(width.saturating_sub(2)).collect();
        format!("{kept}\u{2026} ")
    }
}

mod confirm;
mod send;
pub(crate) use confirm::confirm;
pub(crate) use send::send;

#[cfg(test)]
mod tests;
