//! The shortcuts: those of i3, with Alt as the modifier because the host keeps Super.

use sysdeck_compositor::input::keyboard::{Keysym, ModifiersState};
use sysdeck_wm_tree::{Axis, Direction, Layout, WorkspaceNumber};

use crate::marking::Marking;
use crate::radios;
use crate::shot::Shot;
use crate::starts::Starts;
use crate::swipe::Step;
use crate::wishes::Sizing;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Focus(Direction),
    Move(Direction),
    Split(Axis),
    Layout(Layout),
    Show(WorkspaceNumber),
    SendTo(WorkspaceNumber),
    Terminal,
    Launcher,
    /// The box that finds an entry of the clipboard history and puts it back.
    Clipboard,
    /// The menu to lock, log out, suspend, reboot and power off.
    Session,
    Float,
    Fullscreen,
    FocusMode,
    /// A key of the laptop, done by `sysdeck` with this flag and word.
    Sysdeck(&'static str, &'static str),
    /// Turns the touchpads off and on.
    Touchpad,
    /// The power button: the session service does what was chosen for it, if anything.
    PowerButton,
    Screenshot(Shot),
    /// Starts recording the screen, or stops the recording that is going on.
    Record {
        sound: bool,
    },
    /// The same, of a part of the screen that is chosen first by dragging.
    RecordArea {
        sound: bool,
    },
    /// The same, of the window that has the focus.
    RecordWindow {
        sound: bool,
    },
    /// Pauses the recording that is going on, or goes on with it.
    PauseRecording,
    /// The focused tiled window grows towards a side, or shrinks from it at the screen border.
    Resize(Direction),
    /// Starts or ends the mode in which the direction keys alone resize, as in i3. It is for
    /// when the keys with Ctrl are the host's.
    ResizeMode(bool),
    /// The next key names a mark: the focused window is given it, or the window that has it
    /// gets the focus.
    Mark(Marking),
    /// The key that named the mark, or none if what was pressed cannot name one.
    Marked(Marking, Option<char>),
    /// Puts the focused window away, out of every workspace.
    ToScratchpad,
    /// Brings back a window that was put away, or puts away the one that came.
    Scratchpad,
    /// How large things are on the screen with the keyboard.
    Size(Sizing),
    /// The key of the projector: the next way of using the screens (beside each other, the
    /// same, only the others, only the first).
    Project,
    Lock,
    Close,
    Quit,
    /// A program that `wm.conf` says: its place among the commands of the file.
    Exec(usize),
    /// The next layout of the keyboard, for one that has more than one.
    NextLayout,
    /// A key of the keyboard that starts a program (`starts.rs`).
    Starts(Starts),
    /// The workspace before or after the one the screen with the keyboard shows.
    Step(Step),
}

/// The console that Ctrl+Alt+F1 to F12 ask for: the keyboard gives them a symbol of their own.
pub fn console(key: Keysym) -> Option<i32> {
    let first = Keysym::XF86_Switch_VT_1.raw();
    let number = key.raw().checked_sub(first)?.checked_add(1)?;
    (number <= 12).then(|| i32::try_from(number).ok()).flatten()
}

/// `KEY_TOUCHPAD_TOGGLE` of the kernel plus eight: not every keyboard map gives it a symbol.
pub const TOUCHPAD_CODE: u32 = 530 + 8;

/// The keys of a laptop that need nothing held (those typed with Fn): volume, brightness,
/// what is playing and the touchpad. They work behind the lock too.
pub fn hardware(key: Keysym) -> Option<Action> {
    let (flag, word) = match key {
        Keysym::XF86_TouchpadToggle => return Some(Action::Touchpad),
        Keysym::XF86_PowerOff => return Some(Action::PowerButton),
        // `F14`, which is what an ASUS sends for the key of its microphone with waves.
        Keysym::XF86_Launch5 => ("--volume", "noise-cancel"),
        Keysym::XF86_AudioRaiseVolume => ("--volume", "up"),
        Keysym::XF86_AudioLowerVolume => ("--volume", "down"),
        Keysym::XF86_AudioMute => ("--volume", "mute"),
        Keysym::XF86_AudioMicMute => ("--volume", "mic-mute"),
        Keysym::XF86_MonBrightnessUp => ("--brightness", "screen-up"),
        Keysym::XF86_MonBrightnessDown => ("--brightness", "screen-down"),
        Keysym::XF86_KbdBrightnessUp => ("--brightness", "keyboard-up"),
        Keysym::XF86_KbdBrightnessDown => ("--brightness", "keyboard-down"),
        Keysym::XF86_KbdLightOnOff => ("--brightness", "keyboard-cycle"),
        // Some keyboards say play, others pause, with one key for both.
        Keysym::XF86_AudioPlay | Keysym::XF86_AudioPause => ("--media", "play-pause"),
        Keysym::XF86_AudioNext => ("--media", "next"),
        Keysym::XF86_AudioPrev => ("--media", "previous"),
        Keysym::XF86_AudioStop => ("--media", "stop"),
        _ => return None,
    };
    Some(Action::Sysdeck(flag, word))
}

/// The key that no program can keep: the main modifier with Escape takes the keys back from
/// the window that asked for all of them (`inhibit.rs`).
pub fn takes_keys_back(modifiers: &ModifiersState, key: Keysym) -> bool {
    modifiers.alt && !modifiers.logo && key == Keysym::Escape
}

/// The keys of a laptop that need no modifier but are not for behind the lock: the projector
/// goes through the ways of using the screens, the one of the screen saver locks, sleep or
/// suspend open the menu of the session, which asks before doing anything, and those of a
/// program (calculator, files, mail, home page) start it. The keys of the radios are here too,
/// but, being done by `sysdeck`, they are let through the lock.
fn maker_key(key: Keysym) -> Option<Action> {
    if let Some(starts) = Starts::of_key(key) {
        return Some(Action::Starts(starts));
    }
    // Done by `sysdeck`, so they are let through the lock like the keys of Fn (`input.rs`).
    if let Some(word) = radios::word_of(key) {
        return Some(Action::Sysdeck("--radio", word));
    }
    match key {
        Keysym::XF86_Display => Some(Action::Project),
        Keysym::XF86_ScreenSaver => Some(Action::Lock),
        Keysym::XF86_Sleep | Keysym::XF86_Suspend => Some(Action::Session),
        _ => None,
    }
}

/// What a key does with these modifiers held. `key` is the symbol of the key with no modifier,
/// so Shift does not change what it is called. `None`: the key is for the client.
pub fn action(modifiers: &ModifiersState, key: Keysym) -> Option<Action> {
    if let Some(action) = maker_key(key) {
        return Some(action);
    }
    if key == Keysym::Pause && modifiers.ctrl {
        return Some(Action::PauseRecording);
    }
    if key == Keysym::Print && modifiers.ctrl {
        let sound = modifiers.shift;
        // With Alt too, a part of the screen that the user drags over.
        return Some(if modifiers.alt {
            Action::RecordArea { sound }
        } else {
            Action::Record { sound }
        });
    }
    if key == Keysym::Print && !modifiers.ctrl {
        let shot = match (modifiers.alt, modifiers.shift) {
            (true, _) => Shot::Window,
            (false, true) => Shot::Screen,
            (false, false) => Shot::Area,
        };
        return Some(Action::Screenshot(shot));
    }
    if !modifiers.alt || modifiers.logo {
        return None;
    }
    if modifiers.ctrl {
        return sizing(key)
            .map(Action::Size)
            .or_else(|| direction(key).map(Action::Resize));
    }
    let shift = modifiers.shift;
    if let Some(direction) = direction(key) {
        return Some(if shift {
            Action::Move(direction)
        } else {
            Action::Focus(direction)
        });
    }
    if let Some(number) = workspace(key) {
        return Some(if shift {
            Action::SendTo(number)
        } else {
            Action::Show(number)
        });
    }
    match (key, shift) {
        (Keysym::Return, false) => Some(Action::Terminal),
        (Keysym::d, false) => Some(Action::Launcher),
        (Keysym::c, false) => Some(Action::Clipboard),
        (Keysym::r, shift) => Some(Action::RecordWindow { sound: shift }),
        (Keysym::f, false) => Some(Action::Fullscreen),
        (Keysym::z, false) => Some(Action::ResizeMode(true)),
        (Keysym::m, false) => Some(Action::Mark(Marking::Set)),
        (Keysym::apostrophe, false) => Some(Action::Mark(Marking::Jump)),
        (Keysym::minus, false) => Some(Action::Scratchpad),
        (Keysym::minus, true) => Some(Action::ToScratchpad),
        (Keysym::space, true) => Some(Action::Float),
        (Keysym::space, false) => Some(Action::FocusMode),
        (Keysym::x, true) => Some(Action::Lock),
        (Keysym::q, true) => Some(Action::Close),
        (Keysym::e, true) => Some(Action::Quit),
        (Keysym::p, true) => Some(Action::Session),
        // The key of the projector, for a keyboard that has none: `o` for the outputs.
        (Keysym::o, false) => Some(Action::Project),
        (Keysym::h, false) => Some(Action::Split(Axis::Horizontal)),
        (Keysym::v, false) => Some(Action::Split(Axis::Vertical)),
        (Keysym::s, false) => Some(Action::Layout(Layout::Stacking)),
        (Keysym::w, false) => Some(Action::Layout(Layout::Tabbed)),
        (Keysym::e, false) => Some(Action::Layout(Layout::SplitHorizontal)),
        _ => None,
    }
}

/// The name a key gives a mark: a letter or a digit.
pub fn mark_name(key: Keysym) -> Option<char> {
    key.key_char().filter(char::is_ascii_alphanumeric)
}

/// What a key does in the mode of resizing, with nothing held: the directions resize and
/// Escape or Enter end the mode.
pub fn resizing(key: Keysym) -> Option<Action> {
    match key {
        Keysym::Escape | Keysym::Return => Some(Action::ResizeMode(false)),
        _ => direction(key).map(Action::Resize),
    }
}

/// Plus and minus, wherever the keyboard has them, and zero to leave it to the screen.
fn sizing(key: Keysym) -> Option<Sizing> {
    match key {
        // `=` is the key of `+` on an English keyboard.
        Keysym::plus | Keysym::equal | Keysym::KP_Add => Some(Sizing::Larger),
        Keysym::minus | Keysym::KP_Subtract => Some(Sizing::Smaller),
        Keysym::_0 | Keysym::KP_0 => Some(Sizing::Automatic),
        _ => None,
    }
}

/// The arrows, and the home row as i3 has it (`ñ` is where `;` is on a Spanish keyboard).
fn direction(key: Keysym) -> Option<Direction> {
    match key {
        Keysym::Left | Keysym::j => Some(Direction::Left),
        Keysym::Down | Keysym::k => Some(Direction::Down),
        Keysym::Up | Keysym::l => Some(Direction::Up),
        Keysym::Right | Keysym::semicolon | Keysym::ntilde => Some(Direction::Right),
        _ => None,
    }
}

/// `1` to `9` are those workspaces and `0` is the tenth.
fn workspace(key: Keysym) -> Option<WorkspaceNumber> {
    let digits = [
        Keysym::_1,
        Keysym::_2,
        Keysym::_3,
        Keysym::_4,
        Keysym::_5,
        Keysym::_6,
        Keysym::_7,
        Keysym::_8,
        Keysym::_9,
        Keysym::_0,
    ];
    (1..).zip(digits).find_map(|(number, digit)| {
        (digit == key)
            .then(|| WorkspaceNumber::new(number))
            .flatten()
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
