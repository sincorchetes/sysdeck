//! The box over the panel where the behavior of a saved network is edited.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, Paragraph},
};
use rust_i18n::t;
use sysdeck_core::wifi_settings::{Band, Invalid, MacMode, Metered, PowerSave};
use sysdeck_panel::palette;

use crate::settings::{FIELDS, Field, SettingsForm};

const WIDTH: u16 = 70;
const LABEL: usize = 24;

pub fn draw(form: &SettingsForm, frame: &mut Frame, area: Rect) {
    let mut lines: Vec<Line<'static>> = FIELDS.iter().map(|f| row(form, *f)).collect();
    lines.push(Line::raw(""));
    lines.push(status(form));
    let width = WIDTH.min(area.width);
    let wanted = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let height = wanted.min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let block = Block::bordered()
        .title(format!(" {} ", t!("settings_title", name = form.name)))
        .border_style(Style::new().fg(palette::ACCENT));
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
}

fn row(form: &SettingsForm, field: Field) -> Line<'static> {
    let focused = form.focus == field;
    let cursor = if focused { "_" } else { "" };
    let value = match field {
        Field::Autoconnect => choice(&yes_no(form.autoconnect)),
        Field::Priority => format!("{}{cursor}", form.priority),
        Field::Metered => choice(&metered(form.metered)),
        Field::Mac => choice(&mac(&form.mac)),
        Field::Bssid if form.bssid.is_empty() && !focused => t!("settings_any").into_owned(),
        Field::Bssid => format!("{}{cursor}", form.bssid),
        Field::Band => choice(&band(form.band)),
        Field::PowerSave => choice(&power(form.power_save)),
    };
    let style = if focused {
        Style::new()
            .fg(palette::ACCENT)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(palette::TEXT)
    };
    Line::from(vec![
        Span::raw(if focused { "\u{25b8} " } else { "  " }),
        Span::styled(
            format!("{:<LABEL$}", label(field)),
            Style::new().fg(palette::MUTED),
        ),
        Span::styled(value, style),
    ])
}

fn choice(name: &str) -> String {
    format!("\u{2039} {name} \u{203a}")
}

fn yes_no(on: bool) -> String {
    if on { t!("saved_yes") } else { t!("saved_no") }.into_owned()
}

fn label(field: Field) -> String {
    match field {
        Field::Autoconnect => t!("settings_autoconnect"),
        Field::Priority => t!("settings_priority"),
        Field::Metered => t!("settings_metered"),
        Field::Mac => t!("settings_mac"),
        Field::Bssid => t!("settings_bssid"),
        Field::Band => t!("settings_band"),
        Field::PowerSave => t!("settings_power"),
    }
    .into_owned()
}

fn metered(value: Metered) -> String {
    match value {
        Metered::Unknown => t!("settings_auto"),
        Metered::Yes => t!("saved_yes"),
        Metered::No => t!("saved_no"),
    }
    .into_owned()
}

fn mac(value: &MacMode) -> String {
    match value {
        MacMode::Default => t!("settings_auto").into_owned(),
        MacMode::Permanent => t!("settings_mac_permanent").into_owned(),
        MacMode::Preserve => t!("settings_mac_preserve").into_owned(),
        MacMode::Random => t!("settings_mac_random").into_owned(),
        MacMode::Stable => t!("settings_mac_stable").into_owned(),
        MacMode::Fixed(address) => address.chars().filter(|c| !c.is_control()).collect(),
    }
}

fn band(value: Band) -> String {
    match value {
        Band::Any => t!("settings_any").into_owned(),
        Band::A => "5 GHz".into(),
        Band::Bg => "2.4 GHz".into(),
    }
}

fn power(value: PowerSave) -> String {
    match value {
        PowerSave::Default => t!("settings_auto").into_owned(),
        PowerSave::Ignore => t!("settings_power_ignore").into_owned(),
        PowerSave::Disable => t!("settings_power_disable").into_owned(),
        PowerSave::Enable => t!("settings_power_enable").into_owned(),
    }
}

fn status(form: &SettingsForm) -> Line<'static> {
    let (text, color) = if form.confirming {
        (t!("settings_confirm").into_owned(), palette::WARN)
    } else if let Some(refusal) = form.refusal {
        (refusal_text(refusal), palette::BAD)
    } else {
        (t!("settings_hint").into_owned(), palette::MUTED)
    };
    Line::styled(format!(" {text}"), Style::new().fg(color))
}

fn refusal_text(refusal: Invalid) -> String {
    match refusal {
        Invalid::Priority => t!("settings_bad_priority"),
        Invalid::Bssid | Invalid::Mac => t!("settings_bad_address"),
    }
    .into_owned()
}

#[cfg(test)]
mod tests;
