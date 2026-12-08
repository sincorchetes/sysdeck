//! Detail pane rendering for the selected transient unit, favorite, or `.desktop` entry.

use ratatui::{
    style::Style,
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{model::clean, panel::Row};

pub(super) fn describe(row: Row<'_>) -> Vec<Line<'static>> {
    let field = |key: &str, value: String| {
        Line::from(vec![
            Span::styled(
                format!(" {:<14}", t!(key)),
                Style::new().fg(palette::muted()),
            ),
            Span::styled(clean(&value), Style::new().fg(palette::text())),
        ])
    };
    let mode_text = |terminal: bool| -> String {
        if terminal {
            t!("mode_terminal")
        } else {
            t!("mode_transient")
        }
        .into_owned()
    };

    match row {
        Row::Running(u) => vec![
            field("f_name", u.description.clone()),
            field("f_unit", u.unit.clone()),
            field("f_state", format!("{} ({})", u.active_state, u.sub_state)),
            field("f_mode", mode_text(false)),
        ],
        Row::CustomFav(f) => vec![
            field("f_name", f.name.clone()),
            field("f_exec", f.command_display()),
            field("f_mode", mode_text(f.terminal)),
        ],
        Row::PinnedFav(a) | Row::Catalog(a) => {
            let mut out = vec![
                field("f_name", a.name.clone()),
                field("f_id", a.desktop_id.clone()),
                field("f_exec", a.command_display()),
                field("f_mode", mode_text(a.terminal)),
            ];
            if !a.summary.is_empty() {
                out.push(field("f_summary", a.summary.clone()));
            }
            if !a.categories.is_empty() {
                out.push(field("f_categories", a.categories.clone()));
            }
            out
        }
    }
}
