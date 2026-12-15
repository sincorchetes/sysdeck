//! The menu of the sound indicator: the level as a bar of characters, the mute, the
//! microphone and the outputs. The ids of the entries say what they do, and the outputs are
//! found by what was read when the menu was built (its pins), never by their place now.

use rust_i18n::t;
use sysdeck_audio::default_output::menu::{self, Change, View};
use sysdeck_tray::{Entry, Kind, Toggle};

/// The level, which `Left` and `Right` move.
pub const LEVEL: i32 = 1;
const MUTE_OUTPUT: i32 = 2;
const UNMUTE_OUTPUT: i32 = 3;
const MUTE_MICROPHONE: i32 = 4;
const UNMUTE_MICROPHONE: i32 = 5;
/// The first of the outputs, numbered in the order they were read.
const FIRST_OUTPUT: i32 = 100;
/// The most outputs listed, and the longest name of one.
const MOST_OUTPUTS: usize = 12;
const LONGEST_NAME: usize = 48;
/// How many cells the bar of the level has.
const CELLS: u32 = 10;

/// The level as terminal blocks, as the notice of volume and brightness draws it.
pub fn level_bar(percent: u32, muted: bool) -> String {
    let filled = (percent.min(100) * CELLS + 50) / 100;
    let blocks: String = (0..CELLS)
        .map(|cell| if cell < filled { '█' } else { '░' })
        .collect();
    if muted {
        format!("▕{blocks}▏ {percent}% ({})", t!("bar.sound_muted"))
    } else {
        format!("▕{blocks}▏ {percent}%")
    }
}

fn entry(id: i32, label: String) -> Entry {
    Entry {
        id,
        label,
        kind: Kind::Normal,
        enabled: true,
        toggle: None,
        shortcut: String::new(),
        icon: None,
        children: Vec::new(),
        lazy: false,
    }
}

fn separator() -> Entry {
    Entry {
        kind: Kind::Separator,
        ..entry(0, String::new())
    }
}

fn short(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(LONGEST_NAME)
        .collect()
}

/// The menu for `view`, and what the id of each output stands for.
pub fn build(view: &View) -> (Entry, Vec<String>) {
    let output = view.output;
    let mute = if output.muted {
        entry(UNMUTE_OUTPUT, t!("bar.sound_unmute").into_owned())
    } else {
        entry(MUTE_OUTPUT, t!("bar.sound_mute").into_owned())
    };
    let mut children = vec![entry(LEVEL, level_bar(output.percent, output.muted)), mute];
    if let Some(input) = view.input {
        children.push(if input.muted {
            entry(UNMUTE_MICROPHONE, t!("bar.microphone_unmute").into_owned())
        } else {
            entry(MUTE_MICROPHONE, t!("bar.microphone_mute").into_owned())
        });
    }
    children.push(separator());
    let outputs = view.outputs.iter().take(MOST_OUTPUTS);
    let mut pins = Vec::new();
    for (at, choice) in (FIRST_OUTPUT..).zip(outputs) {
        let mut line = entry(at, short(&choice.label));
        line.toggle = Some(Toggle::Radio(choice.default));
        children.push(line);
        pins.push(choice.id.clone());
    }
    let root = Entry {
        children,
        ..entry(0, String::new())
    };
    (root, pins)
}

/// What the entry `id` asks of the server.
pub fn change_of(id: i32, pins: &[String]) -> Option<Change> {
    match id {
        MUTE_OUTPUT | UNMUTE_OUTPUT => Some(Change::Mute {
            output: true,
            muted: id == MUTE_OUTPUT,
        }),
        MUTE_MICROPHONE | UNMUTE_MICROPHONE => Some(Change::Mute {
            output: false,
            muted: id == MUTE_MICROPHONE,
        }),
        FIRST_OUTPUT.. => {
            let at = usize::try_from(id - FIRST_OUTPUT).ok()?;
            pins.get(at).map(|id| Change::Default { id: id.clone() })
        }
        _ => None,
    }
}

/// The menu as it is now, if there is a server. Blocks.
pub fn read() -> Option<(Entry, Vec<String>)> {
    menu::view().map(|view| build(&view))
}

/// Does what the entry `id` asks. Blocks. Says whether it was done.
pub fn click(id: i32, pins: &[String]) -> bool {
    change_of(id, pins).is_some_and(|change| menu::apply(&change))
}

/// Mutes the output in use, or lets it sound again if `unmute`. Blocks.
pub fn toggle_mute(unmute: bool) -> bool {
    menu::apply(&Change::Mute {
        output: true,
        muted: !unmute,
    })
}

/// Moves the level a step. Blocks. Says whether it was done.
pub fn adjust(up: bool) -> bool {
    menu::apply(&Change::Step { up })
}

#[cfg(test)]
mod tests;
