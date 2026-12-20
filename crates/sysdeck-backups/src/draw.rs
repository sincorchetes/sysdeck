//! What the panel shows: where the person is, the rows, and under them what is going on.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::{Load, ask_box_with, palette};

use crate::{
    model::{Entry, Failure, Kind, Listing, Snapshot},
    panel::BackupsPanel,
    state::{Hint, Place},
    text::{bytes, clean, failure, fit, when},
};

mod foot;

const HOST_WIDTH: usize = 18;
const SOURCE_WIDTH: usize = 28;
const NAME_WIDTH: usize = 48;

pub fn draw(panel: &mut BackupsPanel, frame: &mut Frame, area: Rect) {
    let [head, body, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(2),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(crumb(panel)), head);
    frame.render_widget(Paragraph::new(foot::lines(panel)), foot);
    rows(panel, frame, body);
    if let Some(pin) = &panel.browser.confirm {
        let moment = panel
            .browser
            .place
            .as_ref()
            .map_or_else(String::new, |place| when(place.snapshot.time));
        let question = t!(
            "confirm_question",
            name = clean(&pin.name, 60),
            when = moment
        );
        let lines = [question.into_owned(), t!("confirm_where").into_owned()];
        ask_box_with(frame, body, 70, &lines, &t!("confirm_answers"));
    }
}

fn crumb(panel: &BackupsPanel) -> Line<'static> {
    let mut text = format!(" {}", t!("crumb_snapshots"));
    if let Some(place) = &panel.browser.place {
        let snapshot = &place.snapshot;
        text.push_str(&format!(
            " › {} {} › {}",
            when(snapshot.time),
            clean(&snapshot.host, 30),
            clean(&place.path, 120)
        ));
    }
    Line::styled(
        text,
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )
}

fn rows(panel: &mut BackupsPanel, frame: &mut Frame, area: Rect) {
    let cursor = panel.browser.cursor;
    let lines = match &panel.browser.place {
        None => snapshot_lines(&panel.browser.snapshots),
        Some(place) => tree_lines(place),
    };
    let Some(lines) = lines else {
        return;
    };
    let lines: Vec<_> = lines
        .into_iter()
        .enumerate()
        .map(|(row, line)| mark(line, row == cursor))
        .collect();
    panel.scroll.reveal(cursor, usize::from(area.height));
    panel.scroll.show(frame, area, lines);
}

fn mark(line: Line<'static>, chosen: bool) -> Line<'static> {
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

fn snapshot_lines(load: &Load<Listing<Snapshot>, Failure>) -> Option<Vec<Line<'static>>> {
    match load {
        Load::Idle | Load::Loading => Some(vec![muted(&t!("reading"))]),
        Load::Failed(why) => Some(vec![problem(*why)]),
        Load::Ready(list) if list.rows.is_empty() => Some(vec![muted(&t!("no_snapshots"))]),
        Load::Ready(list) => Some(list.rows.iter().map(snapshot_line).collect()),
    }
}

fn snapshot_line(snapshot: &Snapshot) -> Line<'static> {
    let unit = if snapshot.paths == 1 {
        t!("snapshot_row_one")
    } else {
        t!("snapshot_row_many")
    };
    Line::from(vec![
        Span::styled(
            format!(" {}  ", when(snapshot.time)),
            Style::new().fg(palette::text()),
        ),
        Span::styled(
            fit(&snapshot.host, HOST_WIDTH),
            Style::new().fg(palette::accent()),
        ),
        Span::styled(
            fit(&snapshot.source, SOURCE_WIDTH),
            Style::new().fg(palette::text()),
        ),
        Span::styled(
            format!("{} {unit}", snapshot.paths),
            Style::new().fg(palette::muted()),
        ),
    ])
}

fn tree_lines(place: &Place) -> Option<Vec<Line<'static>>> {
    match &place.tree {
        Load::Idle | Load::Loading => Some(vec![muted(&t!("reading_folder"))]),
        Load::Failed(why) => Some(vec![problem(*why)]),
        Load::Ready(list) if list.rows.is_empty() => Some(vec![muted(&t!("empty_folder"))]),
        Load::Ready(list) => Some(list.rows.iter().map(entry_line).collect()),
    }
}

fn entry_line(entry: &Entry) -> Line<'static> {
    let (mark, color) = match entry.kind {
        Kind::Folder => ("/", palette::accent()),
        Kind::File => (" ", palette::text()),
        Kind::Link => ("@", palette::muted()),
        Kind::Special => ("?", palette::muted()),
    };
    let size = if entry.kind == Kind::File {
        bytes(entry.size)
    } else {
        String::new()
    };
    Line::from(vec![
        Span::styled(format!(" {mark} "), Style::new().fg(color)),
        Span::styled(fit(&entry.name, NAME_WIDTH), Style::new().fg(color)),
        Span::styled(size, Style::new().fg(palette::muted())),
    ])
}

pub(crate) fn muted(text: &str) -> Line<'static> {
    Line::styled(format!(" {text}"), Style::new().fg(palette::muted()))
}

fn problem(why: Failure) -> Line<'static> {
    let words = t!("read_failed", why = failure(why));
    Line::styled(format!(" {words}"), Style::new().fg(palette::bad()))
}

pub(crate) fn hint(hint: Hint) -> String {
    let key = match hint {
        Hint::NothingToRestore => "hint_nothing",
        Hint::OpenASnapshot => "hint_open",
        Hint::RestoreGoing => "hint_going",
        Hint::Starting => "hint_starting",
    };
    t!(key).into_owned()
}
