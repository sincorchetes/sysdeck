//! The list of repositories.

use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_packagekit::Repo;
use sysdeck_panel::palette;

use super::{cell, muted};
use crate::panel::Repos;

pub(super) fn draw(repos: &mut Repos, frame: &mut Frame, area: Rect) {
    let said = match &repos.list {
        None => muted(&t!("loading_repos")),
        Some(Err(reason)) => Line::styled(
            t!("failed", error = reason).into_owned(),
            Style::new().fg(palette::bad()),
        ),
        Some(Ok(list)) if list.is_empty() => muted(&t!("no_repos")),
        Some(Ok(list)) => {
            let height = usize::from(area.height);
            let lines: Vec<Line> = list
                .iter()
                .enumerate()
                .map(|(at, repo)| row(repo, at == repos.selected))
                .collect();
            repos.scroll.reveal(repos.selected, height);
            repos.scroll.show(frame, area, lines);
            return;
        }
    };
    frame.render_widget(Paragraph::new(said).wrap(Wrap { trim: true }), area);
}

fn row(repo: &Repo, selected: bool) -> Line<'static> {
    let (mark, color) = if repo.enabled {
        ("[x] ", palette::good())
    } else {
        ("[ ] ", palette::muted())
    };
    let line = Line::from(vec![
        Span::styled(mark, Style::new().fg(color)),
        Span::styled(cell(&repo.id, 34), Style::new().fg(palette::accent())),
        Span::styled(repo.description.clone(), Style::new().fg(palette::text())),
    ]);
    if selected {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}
