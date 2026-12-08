//! Detail pane rendering for the selected container or local image.

use ratatui::{
    style::Style,
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_panel::{human_bytes, palette};

use crate::{
    model::{Snapshot, clean},
    panel::Row,
};

pub(super) fn describe(snap: &Snapshot, row: Row<'_>) -> Vec<Line<'static>> {
    let field = |key: &str, value: String| {
        Line::from(vec![
            Span::styled(
                format!(" {:<14}", t!(key)),
                Style::new().fg(palette::muted()),
            ),
            Span::styled(clean(&value), Style::new().fg(palette::text())),
        ])
    };
    match row {
        Row::Container(c) => {
            let mut out = vec![
                field("f_name", c.display_name()),
                field("f_id", c.id.clone()),
                field("f_image", c.image.clone()),
                field("f_state", c.status.clone()),
            ];
            if !c.command.is_empty() {
                out.push(field("f_command", c.command.clone()));
            }
            if !c.ports.is_empty() {
                out.push(field("f_ports", c.ports.join(", ")));
            }
            if !c.mounts.is_empty() {
                out.push(field("f_mounts", c.mounts.join(", ")));
            }
            if snap.info.selinux && c.unlabeled_binds > 0 {
                out.push(Line::from(vec![
                    Span::styled(
                        format!(" {:<14}", "SELinux"),
                        Style::new().fg(palette::warn()),
                    ),
                    Span::styled(
                        t!("selinux_bind_hint", count = c.unlabeled_binds).into_owned(),
                        Style::new().fg(palette::warn()),
                    ),
                ]));
            }
            out
        }
        Row::Image(img) => {
            let used = if snap.image_used_by_any(img) {
                t!("in_use_tag").into_owned()
            } else {
                t!("unused_tag").into_owned()
            };
            vec![
                field("f_tag", img.primary_tag()),
                field("f_id", img.id.clone()),
                field("f_size", human_bytes(img.size)),
                field("f_used_by", used),
            ]
        }
    }
}
