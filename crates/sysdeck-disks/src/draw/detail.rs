//! Detail pane below the list of drives, partitions and free gaps.

use ratatui::{
    style::Style,
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_panel::{human_bytes, palette};

use crate::{
    model::{Smart, clean},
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
        Row::Drive(d) => {
            let media = match d.rotation_rate {
                0 => t!("media_ssd").into_owned(),
                rpm if rpm > 0 => t!("media_hdd", rpm = rpm).into_owned(),
                _ => t!("media_unknown").into_owned(),
            };
            let smart = d
                .smart
                .as_ref()
                .map_or_else(|| t!("smart_none").into_owned(), format_smart);
            vec![
                field("f_model", d.model.clone()),
                field("f_size", human_bytes(d.size)),
                field("f_serial", d.serial.clone()),
                field("f_bus", d.bus.clone()),
                field("f_media", media),
                field("f_smart", smart),
            ]
        }
        Row::Block { block: b, .. } => {
            let mut out = vec![
                field("f_device", b.device.clone()),
                field("f_size", human_bytes(b.size)),
                field("f_type", b.id_type.clone()),
                field("f_label", b.label.clone()),
                field("f_uuid", b.uuid.clone()),
            ];
            if let Some(tbl) = &b.table_type {
                out.push(field("f_table", tbl.to_uppercase()));
            }
            if !b.mounts.is_empty() {
                out.push(field("f_mounts", b.mounts.join(", ")));
            }
            if let Some(sp) = b.space {
                out.push(field(
                    "f_space",
                    t!(
                        "space_summary",
                        used = human_bytes(sp.used()),
                        total = human_bytes(sp.total),
                        free = human_bytes(sp.available),
                        pct = sp.percent_used()
                    )
                    .into_owned(),
                ));
            }
            out
        }
        Row::Gap { gap, .. } => vec![
            field("f_device", gap.disk_device.clone()),
            field("f_offset", human_bytes(gap.offset)),
            field("f_size", human_bytes(gap.size)),
        ],
    }
}

fn format_smart(s: &Smart) -> String {
    let state = if s.failing {
        t!("smart_fail")
    } else {
        t!("smart_ok")
    };
    let temp = s
        .temperature_c
        .map_or_else(|| "—".into(), |c| format!("{c} °C"));
    let hours = s
        .power_on_hours
        .map_or_else(|| "—".into(), |h| h.to_string());
    let bad = s.bad_sectors.map_or_else(|| "—".into(), |b| b.to_string());
    t!(
        "smart_summary",
        state = state,
        temp = temp,
        hours = hours,
        bad = bad
    )
    .into_owned()
}
