//! Detail pane rendering for the selected firmware device or LVFS remote.

use ratatui::{
    style::Style,
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_panel::{human_bytes, palette};

use crate::{
    model::{FirmwareDevice, clean},
    panel::Row,
};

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
    match row {
        Row::Device(d) => {
            let ver = if d.bootloader_version.is_empty() {
                d.version.clone()
            } else {
                format!("{} (bootloader {})", d.version, d.bootloader_version)
            };
            let mut out = vec![
                field("f_device", d.display_name()),
                field("f_id", d.device_id.clone()),
                field("f_plugin", d.plugin.clone()),
                field("f_version", ver),
            ];
            if !d.lowest_version.is_empty() {
                out.push(field("f_lowest", d.lowest_version.clone()));
            }
            if !d.summary.is_empty() {
                out.push(field("f_summary", d.summary.clone()));
            }
            if let Some(rel) = d.latest_upgrade() {
                let sz = if rel.size > 0 {
                    format!(" ({})", human_bytes(rel.size))
                } else {
                    String::new()
                };
                out.push(field(
                    "f_upgrade",
                    format!("{}{} — {}", rel.version, sz, rel.summary),
                ));
            }
            out.push(field("f_flags", flag_words(d).join(", ")));
            if !d.update_error.is_empty() {
                out.push(field("f_error", d.update_error.clone()));
            }
            out
        }
        Row::Remote(r) => {
            let state = if r.enabled {
                t!("remote_enabled")
            } else {
                t!("remote_disabled")
            };
            vec![
                field("f_remote", format!("{} ({}) — {}", r.id, r.title, state)),
                field("f_uri", r.metadata_uri.clone()),
            ]
        }
    }
}

fn flag_words(d: &FirmwareDevice) -> Vec<String> {
    let mut words = Vec::new();
    for (on, key) in [
        (d.is_internal(), "internal"),
        (d.is_updatable(), "updatable"),
        (d.requires_ac(), "ac_power_tag"),
        (d.signed_payload(), "signed"),
        (d.is_locked(), "locked"),
        (d.needs_reboot(), "needs_reboot"),
        (d.needs_shutdown(), "needs_shutdown"),
        (d.needs_activation(), "needs_activation"),
    ] {
        if on {
            words.push(t!(key).into_owned());
        }
    }
    words
}
