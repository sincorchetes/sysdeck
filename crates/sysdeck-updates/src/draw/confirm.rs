//! The question before a change: what it would do, and the restart it asks for.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Clear, Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_packagekit::Restart;
use sysdeck_panel::palette;

use super::{describe_restart, muted};
use crate::panel::Confirm;

const CONFIRM_WIDTH: u16 = 72;

pub(super) fn draw_confirm(frame: &mut Frame, area: Rect, confirm: &Confirm) {
    let plan = &confirm.plan;
    let mut lines = vec![
        Line::styled(
            format!(" {}", t!("confirm_question", count = confirm.ids.len())),
            Style::new()
                .fg(palette::text())
                .add_modifier(Modifier::BOLD),
        ),
        Line::raw(""),
        Line::styled(
            format!(
                " {}",
                t!(
                    "confirm_plan",
                    updating = plan.updating,
                    installing = plan.installing,
                    removing = plan.removing.len()
                )
            ),
            Style::new().fg(palette::text()),
        ),
    ];
    if !plan.removing.is_empty() {
        let names: Vec<&str> = plan.removing.iter().take(8).map(String::as_str).collect();
        let more = plan.removing.len().saturating_sub(names.len());
        let mut text = t!("confirm_removing", names = names.join(", ")).into_owned();
        if more > 0 {
            text.push_str(&t!("confirm_more", count = more));
        }
        lines.push(Line::styled(
            format!(" {text}"),
            Style::new().fg(palette::warn()),
        ));
    }
    if plan.is_empty() {
        lines.push(muted(&format!(" {}", t!("confirm_nothing"))));
    }
    if confirm.restart != Restart::None {
        lines.push(Line::styled(
            format!(" {}", describe_restart(confirm.restart)),
            Style::new().fg(palette::warn()),
        ));
    }
    lines.push(Line::raw(""));
    lines.push(muted(&format!(" {}", t!("confirm_hint"))));

    let width = CONFIRM_WIDTH.min(area.width);
    let height = u16::try_from(lines.len() + 2)
        .unwrap_or(u16::MAX)
        .min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let block = Block::bordered()
        .title(format!(" {} ", t!("confirm_title")))
        .border_style(Style::new().fg(palette::accent()));
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        rect,
    );
}
