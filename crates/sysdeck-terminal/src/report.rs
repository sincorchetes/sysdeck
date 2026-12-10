//! The mouse, as the bytes a program that asked for it expects to read (xterm's reports).

use crossterm::event::{KeyModifiers, MouseButton, MouseEventKind};
use vt100::{MouseProtocolEncoding as Encoding, MouseProtocolMode as Mode};

/// Added to the button when the pointer moves.
const MOTION: u8 = 32;
/// The button of a move with none held, and of any release in the old encodings.
const NO_BUTTON: u8 = 3;
/// What the old encodings add to every number so that it is printable.
const OFFSET: u16 = 32;
/// The largest number the UTF-8 encoding may carry (two bytes).
const MAX_UTF8: u16 = 2047;

/// What the mouse did. Buttons are numbered as terminals do: left, middle, right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mouse {
    Press(u8),
    Release(u8),
    /// Moving with a button held.
    Drag(u8),
    /// Moving with none.
    Move,
    WheelUp,
    WheelDown,
}

fn number(button: MouseButton) -> u8 {
    match button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    }
}

impl Mouse {
    /// `None` for what is never reported: the horizontal wheel.
    pub fn of(kind: MouseEventKind) -> Option<Self> {
        Some(match kind {
            MouseEventKind::Down(button) => Self::Press(number(button)),
            MouseEventKind::Up(button) => Self::Release(number(button)),
            MouseEventKind::Drag(button) => Self::Drag(number(button)),
            MouseEventKind::Moved => Self::Move,
            MouseEventKind::ScrollUp => Self::WheelUp,
            MouseEventKind::ScrollDown => Self::WheelDown,
            MouseEventKind::ScrollLeft | MouseEventKind::ScrollRight => return None,
        })
    }

    fn wanted_by(self, mode: Mode) -> bool {
        match self {
            Self::Press(_) | Self::WheelUp | Self::WheelDown => mode != Mode::None,
            Self::Release(_) => !matches!(mode, Mode::None | Mode::Press),
            Self::Drag(_) => matches!(mode, Mode::ButtonMotion | Mode::AnyMotion),
            Self::Move => mode == Mode::AnyMotion,
        }
    }

    fn button(self) -> u8 {
        match self {
            Self::Press(button) | Self::Release(button) => button,
            Self::Drag(button) => button + MOTION,
            Self::Move => NO_BUTTON + MOTION,
            Self::WheelUp => 64,
            Self::WheelDown => 65,
        }
    }
}

fn modifier_bits(modifiers: KeyModifiers) -> u8 {
    [
        (KeyModifiers::SHIFT, 4),
        (KeyModifiers::ALT, 8),
        (KeyModifiers::CONTROL, 16),
    ]
    .iter()
    .filter(|(modifier, _)| modifiers.contains(*modifier))
    .map(|(_, bit)| bit)
    .sum()
}

/// The report of a mouse event at a cell. `None` when the program did not ask for the
/// mouse, or not for this kind of event, or the cell does not fit in its encoding.
pub fn report(
    event: Mouse,
    modifiers: KeyModifiers,
    (row, col): (u16, u16),
    mode: Mode,
    encoding: Encoding,
) -> Option<Vec<u8>> {
    if !event.wanted_by(mode) {
        return None;
    }
    // The oldest mode knows of no modifiers.
    let bits = if mode == Mode::Press {
        0
    } else {
        modifier_bits(modifiers)
    };
    let (x, y) = (col.checked_add(1)?, row.checked_add(1)?);
    let released = matches!(event, Mouse::Release(_));
    match encoding {
        Encoding::Sgr => {
            let end = if released { 'm' } else { 'M' };
            let code = event.button() + bits;
            Some(format!("\x1b[<{code};{x};{y}{end}").into_bytes())
        }
        Encoding::Default | Encoding::Utf8 => {
            let button = if released { NO_BUTTON } else { event.button() };
            let mut bytes = b"\x1b[M".to_vec();
            for value in [u16::from(button + bits), x, y] {
                push(&mut bytes, value.checked_add(OFFSET)?, encoding)?;
            }
            Some(bytes)
        }
    }
}

fn push(bytes: &mut Vec<u8>, value: u16, encoding: Encoding) -> Option<()> {
    if encoding == Encoding::Utf8 {
        let found = char::from_u32(u32::from(value)).filter(|_| value <= MAX_UTF8)?;
        bytes.extend(found.encode_utf8(&mut [0; 4]).as_bytes());
    } else {
        bytes.push(u8::try_from(value).ok()?);
    }
    Some(())
}

#[cfg(test)]
mod tests;
