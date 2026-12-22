//! Drawing the Settings panel: the file, then the choices and the modules, then a line that
//! says how the last change went.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_core::{bar_indicators::Indicator, bar_tray::TrayPosition};
use sysdeck_panel::{palette, palette::Profile};

use crate::{
    model::{ClipboardRow, WallpaperRow},
    panel::SettingsPanel,
};

mod clipboard;
mod wallpaper;

pub fn draw(panel: &mut SettingsPanel, frame: &mut Frame, area: Rect) {
    let [head, body, foot] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    panel.area = body;
    frame.render_widget(Paragraph::new(header(panel)), head);
    let cursor_line = panel.rows().get(panel.cursor).map_or(0, |row| row.line());
    panel.scroll.reveal(cursor_line, usize::from(body.height));
    let lines = lines(panel);
    panel.scroll.show(frame, body, lines);
    frame.render_widget(Paragraph::new(footer(panel)), foot);
}

fn header(panel: &SettingsPanel) -> Vec<Line<'static>> {
    let first = match (&panel.problem, panel.path()) {
        (Some(problem), _) => Line::styled(
            format!(" {}", t!("file_problem", error = problem)),
            Style::new().fg(palette::bad()),
        ),
        (None, Some(path)) => Line::styled(
            format!(" {}", t!("file", path = path)),
            Style::new().fg(palette::muted()),
        ),
        (None, None) => Line::styled(
            format!(" {}", t!("no_file")),
            Style::new().fg(palette::warn()),
        ),
    };
    vec![first, Line::raw("")]
}

fn lines(panel: &SettingsPanel) -> Vec<Line<'static>> {
    let mut lines = vec![
        choice(&t!("row_profile"), &profile_name(panel.profile)),
        choice(&t!("row_icons"), &icons_name(panel.ascii_icons)),
        choice(
            &t!("row_tray_position"),
            &position_name(panel.config.bar_tray.position()),
        ),
        choice(
            &t!("row_tray_overlay"),
            &t!("overlay_percent", percent = panel.config.bar_tray.overlay()),
        ),
        choice(
            &t!("row_indicators_place"),
            &position_name(panel.config.bar_indicators.place()),
        ),
    ];
    lines.extend(Indicator::ALL.into_iter().map(|which| {
        let on = panel.config.bar_indicators.is_on(which);
        choice(&indicator_label(which), &on_off(on))
    }));
    lines.extend(ClipboardRow::ALL.into_iter().map(|row| {
        choice(
            &clipboard::label(row),
            &clipboard::value(row, &panel.config.clipboard),
        )
    }));
    lines.push(choice(
        &t!("row_printing_titles"),
        &on_off(panel.config.printing.show_titles()),
    ));
    lines.push(choice(
        &t!("row_backup_trouble"),
        &on_off(panel.config.backup_notices.trouble()),
    ));
    lines.push(choice(
        &t!("row_backup_success"),
        &on_off(panel.config.backup_notices.success()),
    ));
    let typing = panel.typing.as_ref().map(|line| line.text());
    lines.extend(WallpaperRow::ALL.into_iter().map(|row| {
        choice(
            &wallpaper::label(row),
            &wallpaper::value(row, &panel.config.wallpaper, typing),
        )
    }));
    lines.push(Line::styled(
        format!(" {}", t!("modules_title")),
        Style::new()
            .fg(palette::muted())
            .add_modifier(Modifier::BOLD),
    ));
    lines.extend(panel.modules.iter().map(|module| {
        let on = panel.config.is_enabled(&module.id);
        let mark = if on { "[x]" } else { "[ ]" };
        let color = if on {
            palette::text()
        } else {
            palette::muted()
        };
        Line::styled(
            format!("   {mark} {}", clean(&module.title)),
            Style::new().fg(color),
        )
    }));
    let cursor = panel.rows().get(panel.cursor).map(|row| row.line());
    if let Some(line) = cursor.and_then(|at| lines.get_mut(at)) {
        *line = std::mem::take(line).style(Style::new().bg(palette::surface()));
    }
    lines
}

/// A choice: what it is, and what it is now.
fn choice(label: &str, value: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!(" {label:<24}"), Style::new().fg(palette::text())),
        Span::styled(
            value.to_owned(),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ),
    ])
}

fn footer(panel: &SettingsPanel) -> Line<'static> {
    match &panel.notice {
        Some((text, true)) => Line::styled(format!(" {text}"), Style::new().fg(palette::good())),
        Some((text, false)) => Line::styled(format!(" {text}"), Style::new().fg(palette::bad())),
        None => Line::raw(""),
    }
}

pub(crate) fn profile_name(profile: Profile) -> String {
    match profile {
        Profile::Mocha => t!("profile_mocha"),
        Profile::Latte => t!("profile_latte"),
        Profile::Gruvbox => t!("profile_gruvbox"),
        Profile::Basic16 => t!("profile_basic16"),
    }
    .into_owned()
}

pub(crate) fn position_name(position: TrayPosition) -> String {
    match position {
        TrayPosition::Left => t!("position_left"),
        TrayPosition::Center => t!("position_center"),
        TrayPosition::Right => t!("position_right"),
    }
    .into_owned()
}

fn indicator_label(indicator: Indicator) -> String {
    match indicator {
        Indicator::Record => t!("indicator_record"),
        Indicator::Vpn => t!("indicator_vpn"),
        Indicator::Ethernet => t!("indicator_ethernet"),
        Indicator::Wifi => t!("indicator_wifi"),
        Indicator::Bluetooth => t!("indicator_bluetooth"),
        Indicator::Sound => t!("indicator_sound"),
        Indicator::Power => t!("indicator_power"),
        Indicator::Player => t!("indicator_player"),
        Indicator::Profile => t!("indicator_profile"),
        Indicator::Keyring => t!("indicator_keyring"),
        Indicator::Clipboard => t!("indicator_clipboard"),
        Indicator::Printing => t!("indicator_printing"),
        Indicator::Backups => t!("indicator_backups"),
    }
    .into_owned()
}

fn on_off(on: bool) -> String {
    if on { t!("state_on") } else { t!("state_off") }.into_owned()
}

fn icons_name(ascii: bool) -> String {
    if ascii {
        t!("icons_letters").into_owned()
    } else {
        t!("icons_glyphs").into_owned()
    }
}

/// A title that came from a panel: control characters are not drawn.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests;
