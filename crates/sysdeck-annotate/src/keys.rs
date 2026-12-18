//! What the editor is told and what it answers: the tools, the keys and the outcome.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Line,
    Arrow,
    Rect,
    Ellipse,
    Free,
    Text,
    Pixelate,
    Blur,
}

impl Tool {
    pub const ALL: [Tool; 8] = [
        Tool::Line,
        Tool::Arrow,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Free,
        Tool::Text,
        Tool::Pixelate,
        Tool::Blur,
    ];

    /// The letter that chooses it.
    pub(crate) fn letter(self) -> char {
        match self {
            Tool::Line => 'l',
            Tool::Arrow => 'a',
            Tool::Rect => 'r',
            Tool::Ellipse => 'e',
            Tool::Free => 'p',
            Tool::Text => 't',
            Tool::Pixelate => 'x',
            Tool::Blur => 'b',
        }
    }
}

/// What the keyboard says, as the screen's side puts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Backspace,
    Enter,
    Escape,
    Undo,
    Redo,
}

/// What the picture is to be after a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Editing,
    /// Keep the picture as drawn.
    Keep,
    Cancel,
}
