//! The color of the monitors: the night light and a profile for each, in the `color` file that
//! `sysdeck-wm` reads (`docs/design/color.md`). The panel only writes the file; the compositor
//! follows it by itself.

use std::path::PathBuf;

use crossterm::event::KeyCode;
use ratatui::{
    style::{Modifier, Style},
    text::Line,
};
use rust_i18n::t;
use sysdeck_color::{Wish, config_file, format_clock, read, write};
use sysdeck_panel::{OptionForm, OptionOutcome, palette};

pub mod form;

pub struct Color {
    path: Option<PathBuf>,
    /// What the file said when it was last read or written.
    wish: Wish,
    pub form: Option<OptionForm>,
    notice: Option<String>,
}

impl Color {
    pub fn new() -> Self {
        Self::at(config_file())
    }

    pub(crate) fn at(path: Option<PathBuf>) -> Self {
        Self {
            path,
            wish: Wish::default(),
            form: None,
            notice: None,
        }
    }

    /// Reads the file, which sysdeck-wm and other sessions may have changed.
    pub fn load(&mut self) {
        let Some(path) = &self.path else {
            return;
        };
        match read(path) {
            Ok(wish) => self.wish = wish,
            Err(error) => self.notice = Some(t!("color_read_failed", error = error).into_owned()),
        }
    }

    pub fn is_open(&self) -> bool {
        self.form.is_some()
    }

    pub fn open(&mut self, monitors: &[String]) {
        self.notice = None;
        if self.path.is_none() {
            self.notice = Some(t!("color_no_folder").into_owned());
            return;
        }
        self.load();
        self.form = Some(form::open(&self.wish, monitors));
    }

    /// A key while the form is open.
    pub fn key(&mut self, code: KeyCode, monitors: &[String]) {
        let Some(mut open) = self.form.take() else {
            return;
        };
        match open.handle_key(code) {
            OptionOutcome::Cancelled => return,
            OptionOutcome::Open => {}
            OptionOutcome::Review => match form::read(&open, &self.wish, monitors) {
                Ok(_) => open.ask(t!("ask_color")),
                Err((row, reason)) => open.refuse(row, reason),
            },
            OptionOutcome::Apply => {
                if let Ok(wish) = form::read(&open, &self.wish, monitors) {
                    self.save(wish);
                    return;
                }
            }
        }
        self.form = Some(open);
    }

    fn save(&mut self, wish: Wish) {
        let Some(path) = &self.path else {
            return;
        };
        self.notice = Some(match write(path, &wish) {
            Ok(()) => {
                self.wish = wish;
                t!("color_saved").into_owned()
            }
            Err(error) => t!("color_failed", error = error).into_owned(),
        });
    }

    /// What is wanted, in the lines below the monitors.
    pub fn lines(&self) -> Vec<Line<'static>> {
        let night = &self.wish.night;
        let summary = if night.enabled {
            t!(
                "night_on",
                from = format_clock(night.from),
                to = format_clock(night.to),
                day = night.day.get(),
                warm = night.night.get()
            )
        } else {
            t!("night_off")
        };
        let mut lines = vec![
            Line::styled(
                t!("color_title").into_owned(),
                Style::new()
                    .fg(palette::accent())
                    .add_modifier(Modifier::BOLD),
            ),
            Line::styled(format!("  {summary}"), Style::new().fg(palette::text())),
        ];
        for profile in &self.wish.profiles {
            let text = format!("  {:<10}{}", profile.monitor, profile.path);
            lines.push(Line::styled(text, Style::new().fg(palette::muted())));
        }
        if let Some(notice) = &self.notice {
            lines.push(Line::raw(""));
            lines.push(Line::styled(
                notice.clone(),
                Style::new().fg(palette::muted()),
            ));
        }
        lines
    }
}

#[cfg(test)]
mod tests;
