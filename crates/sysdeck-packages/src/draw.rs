//! Drawing the Packages panel: the list, and over it the question before a change.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_packagekit::{EDIT_REPOS_COMMAND, Package};
use sysdeck_packagekit_view::{Question, draw_confirm};
use sysdeck_panel::palette;

mod file;
mod open;
mod origins;
mod repos;

use crate::{
    panel::{PackagesPanel, Stage, State, installed},
    source::Query,
};

pub fn draw(panel: &mut PackagesPanel, frame: &mut Frame, area: Rect) {
    if let Some(activity) = &mut panel.activity {
        activity.draw(frame, area);
        return;
    }
    let banner = if panel.declarative() { 2 } else { 0 };
    let [head, note, body, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(banner),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(header(panel)), head);
    if banner > 0 {
        frame.render_widget(
            Paragraph::new(t!("declarative").into_owned())
                .style(Style::new().fg(palette::warn()))
                .wrap(Wrap { trim: true }),
            note,
        );
    }
    frame.render_widget(Paragraph::new(footer(panel)), foot);
    if let Some(listed) = &mut panel.repos {
        repos::draw(listed, frame, body);
    } else if panel.open.is_some() {
        open::draw(panel, frame, body);
    } else {
        draw_list(panel, frame, body);
    }
    if let Some(picker) = &mut panel.picker {
        origins::draw(picker, frame, area);
    }
    if let Some(edit) = &panel.editing {
        edit.form.draw(frame, area);
    }
    if let Some(add) = &panel.adding {
        add.form.draw(frame, area);
    }
    file::draw(panel, frame, area);
    if let Stage::ByHand(command) = &panel.stage {
        let (title, said) = if command.starts_with("sudo pacman -U ") {
            (t!("file_title"), t!("by_hand_file_question"))
        } else if command == EDIT_REPOS_COMMAND {
            (t!("by_hand_repos_title"), t!("by_hand_repos_question"))
        } else {
            (t!("by_hand_title"), t!("by_hand_question"))
        };
        let question = Question {
            title: title.into_owned(),
            question: said.into_owned(),
            details: vec![command.clone()],
            warning: None,
            hint: t!("by_hand_hint").into_owned(),
        };
        draw_confirm(frame, area, &question, None);
    }
    if let Stage::Confirming(act, plan) = &panel.stage {
        let (title, question) = act.question();
        let question = Question {
            title,
            question,
            details: act.details(),
            warning: None,
            hint: t!("confirm_hint").into_owned(),
        };
        draw_confirm(frame, area, &question, plan.as_ref());
    }
}

fn draw_list(panel: &mut PackagesPanel, frame: &mut Frame, area: Rect) {
    let said = match &panel.state {
        State::Idle | State::Loading => muted(&t!("loading")),
        _ if panel.only_marked => return draw_rows(panel, frame, area),
        State::Unavailable => Line::styled(
            t!("unavailable").into_owned(),
            Style::new().fg(palette::bad()),
        ),
        State::Failed(reason) => Line::styled(
            t!("failed", error = reason).into_owned(),
            Style::new().fg(palette::bad()),
        ),
        State::Ready if panel.visible().is_empty() => muted(&t!("none")),
        State::Ready => return draw_rows(panel, frame, area),
    };
    frame.render_widget(Paragraph::new(said).wrap(Wrap { trim: true }), area);
}

fn draw_rows(panel: &mut PackagesPanel, frame: &mut Frame, area: Rect) {
    let height = usize::from(area.height);
    panel.scroll.reveal(panel.selected, height);
    // Only what fits is built: there can be thousands.
    let lines: Vec<Line> = panel
        .visible()
        .iter()
        .enumerate()
        .skip(panel.scroll.offset())
        .take(height)
        .map(|(at, p)| row(p, panel.is_marked(&p.id), at == panel.selected))
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
    let count = panel.visible().len();
    sysdeck_panel::click::list(area, panel.scroll.offset(), count, panel.selected);
}

fn header(panel: &PackagesPanel) -> Line<'static> {
    if let Some(text) = &panel.typing {
        return Line::styled(
            format!("{}: {text}\u{2588}", t!("search")),
            Style::new().fg(palette::accent()),
        );
    }
    if let Some(repos) = &panel.repos {
        let mut parts = vec![t!("header_repos", count = repos.all().len()).into_owned()];
        if let Some(daemon) = &panel.daemon {
            parts.push(t!("header_backend", backend = daemon.backend).into_owned());
        }
        return muted(&parts.join("  \u{b7}  "));
    }
    let mut parts = vec![match &panel.query {
        _ if panel.only_marked => t!("header_only_marked").into_owned(),
        Query::Installed => t!("header_installed").into_owned(),
        Query::Search(text) => t!("header_search", text = text).into_owned(),
    }];
    if let Some(name) = panel.origin.as_ref().filter(|_| !panel.only_marked) {
        let name = origins::label(name);
        parts.push(t!("header_origin", name = name).into_owned());
    }
    if panel.state == State::Ready {
        parts.push(t!("header_count", count = panel.visible().len()).into_owned());
    }
    if !panel.marked.is_empty() {
        parts.push(t!("header_marked", count = panel.marked.len()).into_owned());
    }
    if let Some(daemon) = &panel.daemon {
        parts.push(t!("header_backend", backend = daemon.backend).into_owned());
    }
    muted(&parts.join("  \u{b7}  "))
}

fn footer(panel: &PackagesPanel) -> Line<'static> {
    if matches!(panel.stage, Stage::Fetching(_)) {
        return muted(&t!("fetching"));
    }
    if matches!(panel.stage, Stage::ReadingFile(_)) {
        return muted(&t!("loading_about"));
    }
    if matches!(panel.stage, Stage::Planning(_)) {
        return muted(&t!("planning"));
    }
    if let Some((text, good)) = &panel.notice {
        let color = if *good {
            palette::good()
        } else {
            palette::bad()
        };
        return Line::styled(text.clone(), Style::new().fg(color));
    }
    if panel.repos.is_some() {
        let hint = if panel.whole() {
            t!("repos_only_hint")
        } else {
            t!("repos_hint")
        };
        return muted(&hint);
    }
    if panel.open.is_some() {
        return muted(&t!("open_hint"));
    }
    Line::raw("")
}

fn cell(text: &str, wide: usize) -> String {
    let shown: String = text.chars().take(wide - 2).collect();
    format!("{shown:<wide$}")
}

/// Whether it is marked, a dot for what is installed, then the name, version and summary.
fn row(package: &Package, marked: bool, selected: bool) -> Line<'static> {
    let mark = if installed(package) {
        "\u{25cf} "
    } else {
        "  "
    };
    let line = Line::from(vec![
        Span::styled(
            if marked { "[x] " } else { "[ ] " },
            Style::new().fg(palette::accent()),
        ),
        Span::styled(mark, Style::new().fg(palette::good())),
        Span::styled(
            cell(package.id.name(), 30),
            Style::new().fg(palette::accent()),
        ),
        Span::styled(
            cell(package.id.version(), 22),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(package.summary.clone(), Style::new().fg(palette::text())),
    ]);
    if selected {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

fn muted(text: &str) -> Line<'static> {
    Line::styled(text.to_owned(), Style::new().fg(palette::muted()))
}

#[cfg(test)]
mod tests;
