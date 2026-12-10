//! Draws the login screen: a box in the middle with what the current step asks.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Borders, Paragraph},
};
use rust_i18n::t;
use sysdeck_entry::protocol::Reason;

use crate::{
    backend::{Backend, Failure},
    login::{Note, Step},
    screen::Screen,
};

/// Width of the box, in columns.
const WIDTH: u16 = 60;
const CURSOR: char = '▏';
const MASK: char = '•';

pub fn draw<G: Backend>(frame: &mut Frame, screen: &Screen<G>) {
    let mut lines = body(screen);
    lines.push(Line::raw(""));
    lines.extend(notes(screen));
    lines.push(Line::styled(
        help(screen).to_string(),
        Style::new().add_modifier(Modifier::DIM),
    ));
    let height = u16::try_from(lines.len() + 2).unwrap_or(u16::MAX);
    let area = centered(frame.area(), WIDTH, height);
    let block = Block::new()
        .borders(Borders::ALL)
        .title(t!("title").to_string());
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// What the step asks, and what is typed so far.
fn body<G: Backend>(screen: &Screen<G>) -> Vec<Line<'static>> {
    match screen.login().step() {
        Step::User => vec![Line::raw(format!(
            "{} {}{CURSOR}",
            t!("user"),
            screen.typed()
        ))],
        Step::Asking { prompt, secret } => {
            let shown = if *secret {
                MASK.to_string().repeat(screen.typed().chars().count())
            } else {
                screen.typed().to_owned()
            };
            vec![Line::raw(format!("{prompt} {shown}{CURSOR}"))]
        }
        Step::Ready => sessions(screen),
        Step::Started => vec![Line::raw(t!("starting").to_string())],
    }
}

fn sessions<G: Backend>(screen: &Screen<G>) -> Vec<Line<'static>> {
    if screen.sessions().is_empty() {
        return vec![Line::raw(t!("no_sessions").to_string())];
    }
    let mut lines = vec![Line::raw(t!("session").to_string())];
    for (index, session) in screen.sessions().iter().enumerate() {
        let chosen = index == screen.selected();
        let marker = if chosen { '›' } else { ' ' };
        let style = if chosen {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        };
        lines.push(Line::styled(format!("{marker} {}", session.name), style));
    }
    lines
}

fn notes<G: Backend>(screen: &Screen<G>) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = screen
        .login()
        .notes()
        .iter()
        .map(|note| match note {
            Note::Pam { text, .. } => text.clone(),
            Note::BadUser => t!("bad_user").to_string(),
            Note::Rejected => t!("rejected").to_string(),
            Note::Failed(Failure::Words(words)) => t!("failed", reason = words).to_string(),
            Note::Failed(Failure::Reason(reason)) => said(*reason),
        })
        .map(Line::raw)
        .collect();
    if screen.lost() {
        lines.push(Line::raw(t!("lost").to_string()));
    }
    lines
}

/// A code of the manager, in the language of the screen.
fn said(reason: Reason) -> String {
    match reason {
        Reason::MustChangePassword => t!("reason_must_change_password"),
        Reason::AccountExpired => t!("reason_account_expired"),
        Reason::AccountDenied => t!("reason_account_denied"),
        Reason::Unavailable => t!("reason_unavailable"),
        Reason::UnknownSession => t!("reason_unknown_session"),
    }
    .to_string()
}

fn help<G: Backend>(screen: &Screen<G>) -> String {
    match screen.login().step() {
        Step::User => t!("help_user"),
        Step::Asking { .. } => t!("help_asking"),
        Step::Ready => t!("help_ready"),
        Step::Started => t!("starting"),
    }
    .to_string()
}

/// A box of `width` by `height` in the middle of `area`, or all of it if it does not fit.
fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

#[cfg(test)]
mod tests;
