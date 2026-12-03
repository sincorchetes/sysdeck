//! The title, the bar, the log and how it ended.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Gauge, Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{
    activity::{Activity, Entry},
    words,
};

impl Activity {
    pub fn draw(&mut self, frame: &mut Frame, area: Rect) {
        let [title, phase, bar, _, log, foot] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(2),
        ])
        .areas(area);
        let bold = Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD);
        frame.render_widget(
            Paragraph::new(Line::styled(self.title.clone(), bold)),
            title,
        );
        frame.render_widget(Paragraph::new(self.phase()), phase);
        frame.render_widget(self.gauge(), bar);
        self.draw_log(frame, log);
        frame.render_widget(
            Paragraph::new(self.footer()).wrap(Wrap { trim: true }),
            foot,
        );
    }

    fn phase(&self) -> Line<'static> {
        let text = match (&self.outcome, self.progress) {
            (Some(_), _) => words::status(sysdeck_packagekit::Status::Finished),
            (None, Some(progress)) => words::status(progress.status),
            (None, None) => t!("starting").into_owned(),
        };
        Line::styled(text, Style::new().fg(palette::text()))
    }

    /// The percentage PackageKit gives; when it does not know, the bar stays empty and says so.
    fn gauge(&self) -> Gauge<'static> {
        let succeeded = matches!(self.outcome, Some((_, true)));
        let percent = if succeeded {
            Some(100)
        } else {
            self.progress.and_then(|p| p.percent)
        };
        let label = percent.map_or_else(|| "\u{2026}".to_owned(), |p| format!("{p}%"));
        let color = match &self.outcome {
            Some((_, true)) => palette::good(),
            Some((_, false)) => palette::bad(),
            None => palette::accent(),
        };
        Gauge::default()
            .gauge_style(Style::new().fg(color).bg(palette::surface()))
            .percent(u16::from(percent.unwrap_or(0)))
            .label(label)
    }

    fn draw_log(&mut self, frame: &mut Frame, area: Rect) {
        let height = usize::from(area.height);
        let top = self.log.len().saturating_sub(height);
        self.back = self.back.min(top);
        let lines: Vec<Line> = self
            .log
            .iter()
            .skip(top - self.back)
            .take(height)
            .map(entry)
            .collect();
        frame.render_widget(Paragraph::new(lines), area);
    }

    fn footer(&self) -> Vec<Line<'static>> {
        let hint = |text: &str| Line::styled(text.to_owned(), Style::new().fg(palette::muted()));
        match &self.outcome {
            None => vec![Line::raw(""), hint(&t!("hint_running"))],
            Some((text, good)) => {
                let color = if *good {
                    palette::good()
                } else {
                    palette::bad()
                };
                vec![
                    Line::styled(text.clone(), Style::new().fg(color)),
                    hint(&t!("hint_finished")),
                ]
            }
        }
    }
}

fn entry(entry: &Entry) -> Line<'static> {
    match entry {
        Entry::Phase(status) => Line::styled(
            format!("\u{2014} {}", words::status(*status)),
            Style::new().fg(palette::muted()),
        ),
        Entry::Package(info, id) => Line::from(vec![
            Span::styled(
                format!("  {:<16}", words::action(*info)),
                Style::new().fg(palette::accent()),
            ),
            Span::styled(
                format!("{} {} ({})", id.name(), id.version(), id.arch()),
                Style::new().fg(palette::text()),
            ),
        ]),
    }
}

#[cfg(test)]
mod tests;
