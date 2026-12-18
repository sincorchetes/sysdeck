//! What the user is doing over the picture: the tool, the color, the stroke in progress and
//! the text being typed. It knows nothing of the screen: the pointer and the keys come in as
//! points and [`Key`]s, so every rule of the interaction is tested without a compositor.

use crate::document::{Document, MOST_CHARACTERS, MOST_POINTS};
use crate::keys::{Key, Outcome, Tool};
use crate::model::{Op, Point, Rgb, Style, Text};

/// The widths of a line to choose from, and the one it starts with.
const WIDTH_STEPS: [u32; 4] = [2, 4, 6, 10];
const FIRST_WIDTH: usize = 1;
/// A text is this many pixels high, plus this for each pixel of the width.
const TEXT_BASE: u32 = 14;
const TEXT_PER_WIDTH: u32 = 4;
/// What is shown after the last letter of the text being typed.
const CARET: char = '|';

#[derive(Debug, Clone, PartialEq, Eq)]
struct Stroke {
    from: Point,
    to: Point,
    points: Vec<Point>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Typing {
    at: Point,
    text: String,
}

#[derive(Debug, Clone)]
pub struct Editor {
    document: Document,
    palette: Vec<Rgb>,
    color: usize,
    width: usize,
    tool: Tool,
    filled: bool,
    stroke: Option<Stroke>,
    typing: Option<Typing>,
}

impl Editor {
    /// `None` if the picture cannot be, or there are no colors to choose from.
    pub fn new(width: u32, height: u32, palette: Vec<Rgb>) -> Option<Self> {
        if palette.is_empty() {
            return None;
        }
        Some(Self {
            document: Document::new(width, height)?,
            palette,
            color: 0,
            width: FIRST_WIDTH,
            tool: Tool::Arrow,
            filled: false,
            stroke: None,
            typing: None,
        })
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    pub fn color_index(&self) -> usize {
        self.color
    }

    pub fn palette(&self) -> &[Rgb] {
        &self.palette
    }

    /// The width chosen, in pixels.
    pub fn width(&self) -> u32 {
        WIDTH_STEPS[self.width]
    }

    pub fn filled(&self) -> bool {
        self.filled
    }

    pub fn is_typing(&self) -> bool {
        self.typing.is_some()
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn set_tool(&mut self, tool: Tool) {
        self.finish_text();
        self.stroke = None;
        self.tool = tool;
    }

    pub fn set_color(&mut self, index: usize) {
        if index < self.palette.len() {
            self.color = index;
        }
    }

    pub fn next_color(&mut self) {
        self.color = (self.color + 1) % self.palette.len();
    }

    pub fn thicker(&mut self) {
        self.width = (self.width + 1).min(WIDTH_STEPS.len() - 1);
    }

    pub fn thinner(&mut self) {
        self.width = self.width.saturating_sub(1);
    }

    pub fn toggle_fill(&mut self) {
        self.filled = !self.filled;
    }

    pub fn undo(&mut self) {
        self.finish_text();
        self.document.undo();
    }

    pub fn redo(&mut self) {
        self.finish_text();
        self.document.redo();
    }

    pub fn press(&mut self, at: Point) {
        self.finish_text();
        let at = at.inside(self.document.width(), self.document.height());
        if self.tool == Tool::Text {
            self.typing = Some(Typing {
                at,
                text: String::new(),
            });
        } else {
            self.stroke = Some(Stroke {
                from: at,
                to: at,
                points: vec![at],
            });
        }
    }

    /// True if what is shown changed.
    pub fn motion(&mut self, at: Point) -> bool {
        let at = at.inside(self.document.width(), self.document.height());
        let Some(stroke) = self.stroke.as_mut().filter(|stroke| stroke.to != at) else {
            return false;
        };
        stroke.to = at;
        if stroke.points.len() < MOST_POINTS {
            stroke.points.push(at);
        }
        true
    }

    /// The button is let go: what was dragged is drawn, unless it was only a click.
    pub fn release(&mut self, at: Point) {
        self.motion(at);
        let Some(stroke) = self.stroke.take() else {
            return;
        };
        if let Some(op) = self.stroke_op(stroke) {
            // A click draws nothing, and a full list draws no more: neither is a failure.
            let _ = self.document.add(op);
        }
    }

    pub fn key(&mut self, key: Key) -> Outcome {
        if self.typing.is_some() {
            self.type_key(key);
            return Outcome::Editing;
        }
        match key {
            Key::Enter => return Outcome::Keep,
            Key::Escape if self.stroke.is_some() => self.stroke = None,
            Key::Escape => return Outcome::Cancel,
            Key::Undo => self.undo(),
            Key::Redo => self.redo(),
            Key::Char(letter) => self.shortcut(letter),
            Key::Backspace => {}
        }
        Outcome::Editing
    }

    /// The picture as it is now, with what is being drawn or typed on top: what is shown.
    pub fn shown(&self) -> Document {
        let mut shown = self.document.clone();
        let doing = self
            .stroke
            .clone()
            .and_then(|stroke| self.stroke_op(stroke));
        let typing = self.typing.as_ref().map(|typing| {
            let mut text = typing.text.clone();
            text.push(CARET);
            self.text_op(typing.at, text)
        });
        for op in doing.into_iter().chain(typing) {
            let _ = shown.add(op);
        }
        shown
    }

    fn shortcut(&mut self, letter: char) {
        let letter = letter.to_ascii_lowercase();
        if let Some(tool) = Tool::ALL.into_iter().find(|tool| tool.letter() == letter) {
            self.set_tool(tool);
            return;
        }
        match letter {
            'f' => self.toggle_fill(),
            'c' => self.next_color(),
            ']' | '+' => self.thicker(),
            '[' | '-' => self.thinner(),
            _ => {}
        }
    }

    fn type_key(&mut self, key: Key) {
        match key {
            Key::Char(letter) => {
                if let Some(typing) = self.typing.as_mut()
                    && !letter.is_control()
                    && typing.text.chars().count() < MOST_CHARACTERS
                {
                    typing.text.push(letter);
                }
            }
            Key::Backspace => {
                if let Some(typing) = self.typing.as_mut() {
                    typing.text.pop();
                }
            }
            Key::Enter => self.finish_text(),
            Key::Escape => self.typing = None,
            Key::Undo | Key::Redo => {}
        }
    }

    /// What was typed is drawn.
    fn finish_text(&mut self) {
        if let Some(typing) = self.typing.take() {
            let _ = self.document.add(self.text_op(typing.at, typing.text));
        }
    }

    fn style(&self) -> Style {
        Style {
            color: self.palette[self.color],
            width: self.width(),
        }
    }

    fn text_op(&self, at: Point, text: String) -> Op {
        Op::Text(Text {
            at,
            text,
            color: self.palette[self.color],
            size: TEXT_BASE + TEXT_PER_WIDTH * self.width(),
        })
    }

    fn stroke_op(&self, stroke: Stroke) -> Option<Op> {
        let Stroke { from, to, points } = stroke;
        let style = self.style();
        let filled = self.filled;
        match self.tool {
            Tool::Line => Some(Op::Line { from, to, style }),
            Tool::Arrow => Some(Op::Arrow { from, to, style }),
            Tool::Rect => Some(Op::Rect {
                from,
                to,
                style,
                filled,
            }),
            Tool::Ellipse => Some(Op::Ellipse {
                from,
                to,
                style,
                filled,
            }),
            Tool::Free => Some(Op::Free { points, style }),
            Tool::Pixelate => Some(Op::Pixelate { from, to }),
            Tool::Blur => Some(Op::Blur { from, to }),
            // Text is typed, not dragged.
            Tool::Text => None,
        }
    }
}

#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod tests;
