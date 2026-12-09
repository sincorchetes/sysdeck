//! The box over the panel where the IP settings of an interface are edited.

use crate::Backdrop;
use std::borrow::Cow;

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph},
};
use rust_i18n::t;
use sysdeck_core::netconf::{ConfigError, Kind, Method, ParseError};

use crate::{
    click,
    ip_form::{FIELDS, Field, IpForm, Issue, Proto},
    palette,
};

const WIDTH: u16 = 78;
const HEIGHT: u16 = 13;
const LABEL: usize = 24;

pub(crate) fn draw(form: &IpForm, frame: &mut Frame, area: Rect) {
    let width = WIDTH.min(area.width);
    let height = HEIGHT.min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let title = format!(" {} ", t!("edit_title", name = form.name));
    let block = Block::bordered()
        .title(title)
        .border_style(Style::new().fg(palette::accent()));
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(body(form)).block(block), rect);
    click_form(form, frame, rect);
}

/// The rows can be clicked, and so can the keys at the bottom or the answers to the question.
fn click_form(form: &IpForm, frame: &mut Frame, rect: Rect) {
    let hint_row = FIELDS.len() + 1;
    if form.confirming.is_some() {
        // On the gap above the question, which is the line below the rows.
        crate::box_line(frame, rect, FIELDS.len(), &t!("option_answers"));
        return;
    }
    let focus = FIELDS.iter().position(|f| *f == form.focus).unwrap_or(0);
    let flips = |at: usize| matches!(FIELDS[at], Field::Protocol | Field::Method);
    click::rows(click::inside(rect), 0, FIELDS.len(), focus, flips);
    if form.issue.is_none() {
        crate::box_line(frame, rect, hint_row, &t!("edit_hint"));
    }
}

fn body(form: &IpForm) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = FIELDS.iter().map(|f| row(form, *f)).collect();
    lines.push(Line::raw(""));
    lines.push(status(form));
    lines
}

fn row(form: &IpForm, field: Field) -> Line<'static> {
    let focused = form.focus == field;
    let marker = if focused { "\u{25b8} " } else { "  " };
    let label = format!("{:<LABEL$}", label(field));
    let style = if focused {
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(palette::text())
    };
    Line::from(vec![
        Span::raw(marker),
        Span::styled(label, Style::new().fg(palette::muted())),
        Span::styled(value(form, field, focused), style),
    ])
}

fn label(field: Field) -> String {
    match field {
        Field::Protocol => t!("field_protocol"),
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

fn value(form: &IpForm, field: Field, focused: bool) -> String {
    let page = form.page();
    match field {
        Field::Protocol => format!("\u{2039} {} \u{203a}", proto(form.proto)),
        Field::Method => format!("\u{2039} {} \u{203a}", method(page.method)),
        Field::IgnoreAutoDns => switch(page.ignore_auto_dns),
        Field::NeverDefault => switch(page.never_default),
        _ => {
            let text = page.text(field).unwrap_or("");
            // Show the end of what is typed, which is where the typing is.
            let room = usize::from(WIDTH) - LABEL - 6;
            let skip = text.chars().count().saturating_sub(room);
            let shown: String = text.chars().skip(skip).collect();
            if focused { format!("{shown}_") } else { shown }
        }
    }
}

fn proto(proto: Proto) -> &'static str {
    match proto {
        Proto::V4 => "IPv4",
        Proto::V6 => "IPv6",
    }
}

fn switch(on: bool) -> String {
    if on { "[x]" } else { "[ ]" }.to_owned()
}

fn method(method: Method) -> String {
    match method {
        Method::Auto => t!("method_auto"),
        Method::Dhcp => t!("method_dhcp"),
        Method::Manual => t!("method_manual"),
        Method::LinkLocal => t!("method_link_local"),
        Method::Ignore => t!("method_ignore"),
        Method::Disabled => t!("method_disabled"),
    }
    .into_owned()
}

/// The question, the mistake, or the keys, in that order of importance.
fn status(form: &IpForm) -> Line<'static> {
    if form.confirming.is_some() {
        let question = t!("edit_confirm", name = form.name);
        return Line::styled(format!(" {question}"), Style::new().fg(palette::warn()));
    }
    if let Some(issue) = &form.issue {
        let text = format!(" {}", issue_text(issue));
        return Line::styled(text, Style::new().fg(palette::bad()));
    }
    Line::styled(
        format!(" {}", t!("edit_hint")),
        Style::new().fg(palette::muted()),
    )
}

/// What is wrong, in words the user can act on, saying which family it is in.
pub(crate) fn issue_text(issue: &Issue) -> String {
    let what = match issue {
        Issue::Parse(_, field, error) => parse_text(*field, *error),
        Issue::Config(_, error) => config_text(error),
    };
    t!("issue_in", family = proto(issue.proto()), what = what).into_owned()
}

fn parse_text(field: Field, error: ParseError) -> Cow<'static, str> {
    let field = label(field);
    match error {
        ParseError::TooLong => t!("issue_too_long", field = field),
        ParseError::Address => t!("issue_address", field = field),
        ParseError::Prefix => t!("issue_prefix", field = field),
        ParseError::Route => t!("issue_route", field = field),
    }
}

fn config_text(error: &ConfigError) -> Cow<'static, str> {
    match error {
        ConfigError::NoAddress => t!("issue_no_address"),
        ConfigError::NotManual => t!("issue_not_manual"),
        ConfigError::BadMethod => t!("issue_bad_method"),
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
