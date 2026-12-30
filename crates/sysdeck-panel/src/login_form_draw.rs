//! The box over the panel where the login of an 802.1X network is typed.

use crate::Backdrop;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph},
};
use rust_i18n::t;
use sysdeck_core::eap::{Inner, Invalid, Method};

use crate::{
    click,
    login_form::{Field, LoginForm},
    palette,
};
const WIDTH: u16 = 72;
const LABEL: usize = 24;

pub(crate) fn draw(form: &LoginForm, frame: &mut Frame, area: Rect) {
    let width = WIDTH.min(area.width);
    let room = usize::from(width).saturating_sub(LABEL + 6);
    let mut lines: Vec<Line<'static>> = form
        .fields()
        .iter()
        .map(|field| row(form, *field, room))
        .collect();
    lines.push(Line::raw(""));
    lines.push(status(form));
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
        .title(format!(" {} ", clean(&form.title)))
        .border_style(Style::new().fg(palette::accent()));
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
    let fields = form.fields();
    let focus = fields.iter().position(|f| *f == form.focus).unwrap_or(0);
    click::rows(click::inside(rect), 0, fields.len(), focus, |at| {
        fields[at].is_choice()
    });
    if form.refusal.is_none() {
        crate::box_line(frame, rect, fields.len() + 1, &t!("login_hint"));
    }
}

fn row(form: &LoginForm, field: Field, room: usize) -> Line<'static> {
    let focused = form.focus == field;
    let (shown, muted) = value(form, field, focused);
    let style = if focused {
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD)
    } else if muted {
        Style::new().fg(palette::muted())
    } else {
        Style::new().fg(palette::text())
    };
    Line::from(vec![
        Span::raw(if focused { "\u{25b8} " } else { "  " }),
        Span::styled(
            format!("{:<LABEL$}", label(field)),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(tail(&shown, room), style),
    ])
}

/// What a row shows, and whether it is only a hint of what an empty field means.
fn value(form: &LoginForm, field: Field, focused: bool) -> (String, bool) {
    let cursor = if focused { "_" } else { "" };
    match field {
        Field::Method => (choice(method_name(form.method)), false),
        Field::Inner => (
            choice(&form.inner.map(inner_name).unwrap_or_default()),
            false,
        ),
        _ if field.is_secret() => (
            format!("{}{cursor}", "*".repeat(form.secret_len(field))),
            false,
        ),
        _ => {
            let text = clean(form.text_of(field));
            match (text.is_empty(), field, focused) {
                (true, Field::CaCertificate, false) => (t!("login_system_ca").into_owned(), true),
                (true, Field::Anonymous | Field::Domain, false) => {
                    (t!("login_optional").into_owned(), true)
                }
                _ => (format!("{text}{cursor}"), false),
            }
        }
    }
}

fn choice(name: &str) -> String {
    format!("\u{2039} {name} \u{203a}")
}

fn label(field: Field) -> String {
    match field {
        Field::Method => t!("login_field_method"),
        Field::Inner => t!("login_field_inner"),
        Field::Identity => t!("login_field_identity"),
        Field::Anonymous => t!("login_field_anonymous"),
        Field::Password => t!("login_field_password"),
        Field::CaCertificate => t!("login_field_ca"),
        Field::Domain => t!("login_field_domain"),
        Field::ClientCertificate => t!("login_field_client"),
        Field::PrivateKey => t!("login_field_key"),
        Field::KeyPassword => t!("login_field_key_password"),
    }
    .into_owned()
}

fn method_name(method: Method) -> &'static str {
    match method {
        Method::Peap => "PEAP",
        Method::Ttls => "TTLS",
        Method::Tls => "TLS",
        Method::Pwd => "PWD",
    }
}

fn inner_name(inner: Inner) -> String {
    match inner {
        Inner::MsChapV2 => "MSCHAPv2",
        Inner::Gtc => "GTC",
        Inner::Md5 => "MD5",
        Inner::Pap => "PAP",
        Inner::Chap => "CHAP",
    }
    .into()
}

fn status(form: &LoginForm) -> Line<'static> {
    let (text, color): (String, Color) = match form.refusal {
        Some(refusal) => (refusal_text(refusal), palette::bad()),
        None => (t!("login_hint").into_owned(), palette::muted()),
    };
    Line::styled(format!(" {text}"), Style::new().fg(color))
}

fn refusal_text(invalid: Invalid) -> String {
    match invalid {
        Invalid::Identity => t!("login_bad_identity"),
        Invalid::Anonymous => t!("login_bad_text"),
        Invalid::Password => t!("login_bad_password"),
        Invalid::Inner => t!("login_bad_inner"),
        Invalid::CaPath | Invalid::ClientCert | Invalid::PrivateKey => t!("login_bad_path"),
        Invalid::Domain => t!("login_bad_domain"),
        Invalid::NoDomain => t!("login_needs_domain"),
        Invalid::NoUser => t!("login_no_user"),
    }
    .into_owned()
}

/// What was typed or what a profile says is untrusted: control characters are replaced.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// The end of `text` when it is longer than `room`, which is where one types.
fn tail(text: &str, room: usize) -> String {
    let length = text.chars().count();
    if length <= room {
        return text.to_owned();
    }
    let kept: String = text.chars().skip(length - room.saturating_sub(1)).collect();
    format!("\u{2026}{kept}")
}

#[cfg(test)]
mod tests;
