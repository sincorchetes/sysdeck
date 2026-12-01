//! The box over the panel where the IPv4 settings of an interface are edited.

use crate::palette;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, Paragraph},
};
use rust_i18n::t;
use sysdeck_core::netconf::{ConfigError, Kind, Method, ParseError};

use crate::ipv4_form::{FIELDS, Field, Ipv4Form, Issue};

const WIDTH: u16 = 78;
const HEIGHT: u16 = 12;
const LABEL: usize = 24;

pub(crate) fn draw(editor: &Ipv4Form, frame: &mut Frame, area: Rect) {
    let width = WIDTH.min(area.width);
    let height = HEIGHT.min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let title = format!(" {} ", t!("edit_title", name = editor.name));
    let block = Block::bordered()
        .title(title)
        .border_style(Style::new().fg(palette::ACCENT));
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(body(editor)).block(block), rect);
}

fn body(editor: &Ipv4Form) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = FIELDS.iter().map(|f| row(editor, *f)).collect();
    lines.push(Line::raw(""));
    lines.push(status(editor));
    lines
}

fn row(editor: &Ipv4Form, field: Field) -> Line<'static> {
    let focused = editor.focus == field;
    let marker = if focused { "\u{25b8} " } else { "  " };
    let label = format!("{:<LABEL$}", label(field));
    let value = value(editor, field, focused);
    let style = if focused {
        Style::new()
            .fg(palette::ACCENT)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(palette::TEXT)
    };
    Line::from(vec![
        Span::raw(marker),
        Span::styled(label, Style::new().fg(palette::MUTED)),
        Span::styled(value, style),
    ])
}

fn label(field: Field) -> String {
    match field {
        Field::Method => t!("field_method"),
        Field::Addresses => t!("field_addresses"),
        Field::Gateway => t!("field_gateway"),
        Field::Dns => t!("field_dns"),
        Field::IgnoreAutoDns => t!("field_ignore_auto_dns"),
        Field::Routes => t!("field_routes"),
        Field::NeverDefault => t!("field_never_default"),
    }
    .into_owned()
}

fn value(editor: &Ipv4Form, field: Field, focused: bool) -> String {
    match field {
        Field::Method => format!("\u{2039} {} \u{203a}", method(editor.method)),
        Field::IgnoreAutoDns => switch(editor.ignore_auto_dns),
        Field::NeverDefault => switch(editor.never_default),
        _ => {
            let text = editor.text(field).unwrap_or("");
            // Show the end of what is typed, which is where the typing is.
            let room = usize::from(WIDTH) - LABEL - 6;
            let skip = text.chars().count().saturating_sub(room);
            let shown: String = text.chars().skip(skip).collect();
            if focused { format!("{shown}_") } else { shown }
        }
    }
}

fn switch(on: bool) -> String {
    if on { "[x]" } else { "[ ]" }.to_owned()
}

fn method(method: Method) -> String {
    match method {
        Method::Auto => t!("method_auto"),
        Method::Manual => t!("method_manual"),
        Method::LinkLocal => t!("method_link_local"),
        Method::Disabled => t!("method_disabled"),
    }
    .into_owned()
}

/// The question, the mistake, or the keys, in that order of importance.
fn status(editor: &Ipv4Form) -> Line<'static> {
    if editor.confirming.is_some() {
        let question = t!("edit_confirm", name = editor.name);
        return Line::styled(format!(" {question}"), Style::new().fg(palette::WARN));
    }
    if let Some(issue) = &editor.issue {
        return Line::styled(
            format!(" {}", issue_text(issue)),
            Style::new().fg(palette::BAD),
        );
    }
    Line::styled(
        format!(" {}", t!("edit_hint")),
        Style::new().fg(palette::MUTED),
    )
}

/// What is wrong, in words the user can act on.
pub(crate) fn issue_text(issue: &Issue) -> String {
    match issue {
        Issue::Parse(field, error) => {
            let field = label(*field);
            match error {
                ParseError::TooLong => t!("issue_too_long", field = field),
                ParseError::Address => t!("issue_address", field = field),
                ParseError::Prefix => t!("issue_prefix", field = field),
                ParseError::Route => t!("issue_route", field = field),
            }
        }
        Issue::Config(error) => config_text(error),
    }
    .into_owned()
}

fn config_text(error: &ConfigError) -> std::borrow::Cow<'static, str> {
    match error {
        ConfigError::NoAddress => t!("issue_no_address"),
        ConfigError::NotManual => t!("issue_not_manual"),
        ConfigError::TooMany(Kind::Addresses) => t!("issue_too_many_addresses"),
        ConfigError::TooMany(Kind::Dns) => t!("issue_too_many_dns"),
        ConfigError::TooMany(Kind::Routes) => t!("issue_too_many_routes"),
        ConfigError::BadPrefix(prefix) => t!("issue_bad_prefix", prefix = prefix),
        ConfigError::Unusable(address) => t!("issue_unusable", address = address),
        ConfigError::GatewayIsOwn(address) => t!("issue_gateway_own", address = address),
        ConfigError::GatewayOffLink(address) => t!("issue_gateway_off_link", address = address),
        ConfigError::BadDestination => t!("issue_bad_destination"),
    }
}

#[cfg(test)]
mod tests;
