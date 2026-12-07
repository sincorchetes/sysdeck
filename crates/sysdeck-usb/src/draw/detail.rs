//! Detail pane rendering for the selected USB or Thunderbolt device.

use ratatui::{
    style::Style,
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{
    model::{BoltStatus, GuardTarget, UsbDevice, clean},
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
        Row::Usb(d) => {
            let classes: Vec<String> = d
                .classes
                .iter()
                .map(|c| t!(c.i18n_key()).into_owned())
                .collect();
            let guard = match (d.guard_id, d.guard_target) {
                (Some(id), Some(target)) => format!("#{id} ({})", target.word()),
                _ => "—".into(),
            };
            vec![
                field("f_name", d.display_name()),
                field("f_port", d.port.clone()),
                field("f_usb_id", d.usb_id()),
                field("f_serial", d.serial.clone()),
                field("f_speed", format_speed(&d.speed_mbps)),
                field("f_classes", classes.join(", ")),
                field("f_state", usb_state_word(d)),
                field("f_guard", guard),
            ]
        }
        Row::Bolt(b) => {
            let gen_label = match b.generation {
                4 => "Thunderbolt 4 / USB4".to_owned(),
                g if g > 0 => format!("Thunderbolt {g}"),
                _ => "—".into(),
            };
            vec![
                field("f_name", b.display_name()),
                field("f_uid", b.uid.clone()),
                field("f_gen", gen_label),
                field("f_state", bolt_status_word(b.status)),
                field("f_policy", b.policy.clone()),
            ]
        }
    }
}

pub(super) fn format_speed(speed_mbps: &str) -> String {
    match speed_mbps {
        "" => "—".into(),
        "5000" => "5 Gbps".into(),
        "10000" => "10 Gbps".into(),
        "20000" => "20 Gbps".into(),
        "40000" => "40 Gbps".into(),
        other => format!("{other} Mbps"),
    }
}

pub(super) fn usb_state_word(d: &UsbDevice) -> String {
    match d.guard_target {
        Some(GuardTarget::Allow) => t!("authorized").into_owned(),
        Some(GuardTarget::Block) => t!("blocked").into_owned(),
        Some(GuardTarget::Reject) => t!("rejected").into_owned(),
        None if d.authorized => t!("authorized").into_owned(),
        None => t!("unauthorized").into_owned(),
    }
}

pub(super) fn bolt_status_word(status: BoltStatus) -> String {
    match status {
        BoltStatus::Authorized => t!("authorized").into_owned(),
        BoltStatus::Connected | BoltStatus::Connecting => t!("tb_connected").into_owned(),
        BoltStatus::Authorizing => t!("tb_authorizing").into_owned(),
        BoltStatus::AuthError => t!("tb_auth_error").into_owned(),
        BoltStatus::Disconnected | BoltStatus::Unknown => t!("tb_disconnected").into_owned(),
    }
}
