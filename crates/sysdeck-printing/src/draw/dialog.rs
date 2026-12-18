//! The form to add a printer, drawn in place of the tables while it is open.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{
    add::{Field, Form},
    connection::{Kind, Refused},
    helper::Driver,
    text::clean,
};

/// Where the values start, so the rows line up.
const LABEL_WIDTH: usize = 26;

pub fn draw(form: &Form, frame: &mut Frame, area: Rect) {
    let mut lines = vec![Line::styled(
        format!(" {}", t!("add_title")),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )];
    if let Some(uri) = &form.fixed {
        lines.push(Line::raw(format!(
            " {:<LABEL_WIDTH$}{}",
            t!("add_found"),
            clean(uri.as_str(), 120)
        )));
    }
    lines.extend(form.fields().iter().map(|field| row(form, *field)));
    if let Some(note) = note(form) {
        lines.push(Line::styled(
            format!(" {note}"),
            Style::new().fg(palette::warn()),
        ));
    }
    if let Some(refused) = form.refused {
        lines.push(Line::styled(
            format!(" {}", refusal(refused)),
            Style::new().fg(palette::bad()),
        ));
    }
    lines.push(Line::styled(format!(" {}", t!("add_keys")), muted()));
    frame.render_widget(Paragraph::new(lines), area);
}

fn muted() -> Style {
    Style::new().fg(palette::muted())
}

fn row(form: &Form, field: Field) -> Line<'static> {
    let focused = form.focus == field;
    let label = format!(" {:<LABEL_WIDTH$}", label(field));
    let value = match field {
        Field::Connection => format!("< {} >", kind(form.kind)),
        Field::Driver => format!("< {} >", driver(form)),
        Field::Host => text(&form.host, focused, ""),
        Field::Port => text(&form.port, focused, &form.kind.default_port().to_string()),
        Field::Resource => text(&form.resource, focused, hint(form.kind)),
        Field::Search => text(&form.search, focused, ""),
        Field::Name => text(&form.name, focused, ""),
    };
    let style = if focused {
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD)
    } else {
        Style::new()
    };
    Line::from(vec![Span::styled(label, style), Span::styled(value, style)])
}

/// What is typed, with a mark after it on the row that has the keys; the default of an empty
/// field is shown as a hint.
fn text(typed: &str, focused: bool, hint: &str) -> String {
    let shown = if typed.is_empty() { hint } else { typed };
    let mark = if focused { "\u{258f}" } else { "" };
    format!("{}{mark}", clean(shown, 120))
}

fn hint(kind: Kind) -> &'static str {
    match kind {
        Kind::Ipps | Kind::Ipp => "ipp/print",
        Kind::Socket => "",
        Kind::Lpd => "queue",
    }
}

fn label(field: Field) -> String {
    match field {
        Field::Connection => t!("add_connection"),
        Field::Host => t!("add_host"),
        Field::Port => t!("add_port"),
        Field::Resource => t!("add_resource"),
        Field::Search => t!("add_search"),
        Field::Driver => t!("add_driver"),
        Field::Name => t!("add_name"),
    }
    .into_owned()
}

fn kind(kind: Kind) -> String {
    match kind {
        Kind::Ipps => t!("kind_ipps"),
        Kind::Ipp => t!("kind_ipp"),
        Kind::Socket => t!("kind_socket"),
        Kind::Lpd => t!("kind_lpd"),
    }
    .into_owned()
}

fn driver(form: &Form) -> String {
    form.drivers
        .get(form.driver)
        .map_or_else(|| driver_name(&Driver::Driverless), driver_name)
}

/// The driver as the user reads it, in the row and in the question.
pub fn driver_name(driver: &Driver) -> String {
    match driver {
        Driver::Installed(name) => clean(name.as_str(), 100),
        Driver::Driverless => t!("driver_driverless").into_owned(),
    }
}

/// A connection that is neither encrypted nor authenticated says so.
fn note(form: &Form) -> Option<String> {
    (form.fixed.is_none() && form.kind.is_plain()).then(|| t!("add_plain_note").into_owned())
}

fn refusal(refused: Refused) -> String {
    match refused {
        Refused::Host => t!("refused_host"),
        Refused::Port => t!("refused_port"),
        Refused::Resource => t!("refused_resource"),
        Refused::Queue => t!("refused_queue"),
        Refused::Usb => t!("refused_usb"),
        Refused::Name => t!("refused_name"),
    }
    .into_owned()
}

#[cfg(test)]
mod tests;
