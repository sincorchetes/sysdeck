//! The picture of the window: the same words as in the dashboard, in a panel like its own.

use rust_i18n::t;
use sysdeck_auth::prompt::Request;
use sysdeck_canvas::{Canvas, Line, SIDE, TOP, Writer, color};
use sysdeck_look::Colors;

pub const WIDTH: u32 = 480;
const PADDING: u32 = 14;
const TEXT_WIDTH: u32 = WIDTH - 2 * (SIDE + PADDING);
const MASK: char = '•';
const CURSOR: char = '▏';
/// The most of what is typed that is drawn: how long a long password is stays untold.
const MARKS: usize = 32;
/// What polkit and PAM say is cut here.
const LONGEST: usize = 300;

/// What a line is for, which gives it its size and color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Title,
    What,
    Quiet,
    Wrong,
    Typed,
    Gap,
}

/// The lines of a request, from the top.
pub fn words(request: &Request) -> Vec<(String, Role)> {
    let challenge = &request.challenge;
    let what = match challenge.message.as_str() {
        "" => &challenge.action_id,
        message => message,
    };
    let mut lines = vec![
        (t!("auth.title").into_owned(), Role::Title),
        (clean(what), Role::What),
        (
            t!("auth.as_user", user = clean(&challenge.user)).into_owned(),
            Role::Quiet,
        ),
        (String::new(), Role::Gap),
    ];
    for notice in &request.notices {
        let role = if notice.error {
            Role::Wrong
        } else {
            Role::Quiet
        };
        lines.push((clean(&notice.text), role));
    }
    if let Some(count) = request.attempts_left {
        lines.push((
            t!("auth.attempts_left", count = count).into_owned(),
            Role::Wrong,
        ));
    }
    lines.push(match &request.question {
        Some(question) => {
            let typed = if question.echo {
                clean(&request.typed)
            } else {
                MASK.to_string()
                    .repeat(request.typed.chars().count().min(MARKS))
            };
            (
                format!("{}{typed}{CURSOR}", clean(&question.text)),
                Role::Typed,
            )
        }
        None => (t!("auth.waiting").into_owned(), Role::Quiet),
    });
    lines.push((String::new(), Role::Gap));
    lines.push((t!("auth.help").into_owned(), Role::Quiet));
    lines
}

/// What comes from outside has no control characters and an end.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(LONGEST)
        .collect()
}

/// The lines shaped, so the height is known before there is anywhere to draw them. The title
/// goes on the top line of the panel.
pub struct Sheet(Vec<(Option<Line>, Role)>, String);

impl Sheet {
    pub fn new(writer: &mut Writer, request: &Request) -> Self {
        let mut words = words(request).into_iter();
        let title = words.next().map(|(text, _)| text).unwrap_or_default();
        let lines = words
            .map(|(text, role)| {
                let (size, most, bold) = match role {
                    Role::Title => (13.0, 1, true),
                    Role::What => (15.0, 4, true),
                    Role::Typed => (15.0, 2, false),
                    _ => (12.0, 3, false),
                };
                let width = TEXT_WIDTH as f32;
                let line =
                    (role != Role::Gap).then(|| writer.paragraph(&text, size, width, most, bold));
                (line, role)
            })
            .collect();
        Self(lines, title)
    }

    pub fn height(&self) -> u32 {
        let lines: u32 = self.0.iter().map(|(line, _)| tall(line.as_ref())).sum();
        lines + TOP + SIDE + 2 * PADDING
    }

    /// Fills `pixels`, [`WIDTH`] by [`Self::height`], with `scale` of them to each.
    pub fn draw(&mut self, writer: &mut Writer, (pixels, scale): (&mut [u8], u32), colors: Colors) {
        pixels.fill(0);
        let height = self.height();
        let mut canvas = Canvas::scaled(pixels, WIDTH, scale);
        let (edge, fill) = (color(colors.accent), color(colors.base));
        canvas.panel(0, WIDTH, height, edge, fill);
        writer.title(&mut canvas, 0, &self.1, edge, fill);
        let left = i32::try_from(SIDE + PADDING).unwrap_or(0);
        let mut top = TOP + PADDING;
        for (line, role) in &mut self.0 {
            let ink = color(match role {
                Role::Title => colors.accent,
                Role::Quiet | Role::Gap => colors.muted,
                Role::Wrong => colors.bad,
                Role::What | Role::Typed => colors.text,
            });
            let height = tall(line.as_ref());
            if let Some(line) = line {
                let at = i32::try_from(top).unwrap_or(0);
                writer.draw(&mut canvas, line, left, at, ink);
            }
            top += height;
        }
    }
}

/// A gap is half a line of the small text.
fn tall(line: Option<&Line>) -> u32 {
    line.map_or(8, Line::height)
}

#[cfg(test)]
mod tests;
