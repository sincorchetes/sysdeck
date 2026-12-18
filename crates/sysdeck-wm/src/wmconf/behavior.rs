//! What `wm.conf` says of how the desktop behaves:
//!
//! ```text
//! focus-follows-mouse on
//! primary-selection off
//! workspace 3 output DP-1
//! workspace 4 output HDMI-A-1
//! ```
//!
//! `focus-follows-mouse` gives the focus to the window the pointer moves onto, with no click.
//! `primary-selection off` stops what is selected with the pointer from being offered to the
//! middle button: no program can set the selection of the middle button, so there is nothing
//! to paste with it (the clipboard of Ctrl+C is not touched). It is on unless the file says off.
//! `workspace N output NAME` says which screen workspace `N` is shown on (by the name of its
//! connector, which is what the Display panel lists), when that screen is there.

use sysdeck_wm_tree::WorkspaceNumber;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Behavior {
    pub focus_follows_mouse: bool,
    /// The selection of the middle button is refused (`primary-selection off`).
    pub primary_selection_off: bool,
    /// The screen each workspace is shown on, by the name of its connector.
    pub homes: Vec<(WorkspaceNumber, String)>,
}

/// The longest name of a connector.
const LONGEST_NAME: usize = 32;

fn connector(name: &str) -> Result<String, String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._:-".contains(c);
    match !name.is_empty() && name.len() <= LONGEST_NAME && name.chars().all(plain) {
        true => Ok(name.to_owned()),
        false => Err(format!("{name:?} is not the name of a connector")),
    }
}

fn workspace(number: &str) -> Result<WorkspaceNumber, String> {
    number
        .parse::<u8>()
        .ok()
        .and_then(WorkspaceNumber::new)
        .ok_or_else(|| "a workspace is a number from 1 to 10".to_owned())
}

/// Takes a line that begins with `focus-follows-mouse` or `workspace`.
pub fn directive(name: &str, rest: &[String], behavior: &mut Behavior) -> Result<(), String> {
    match (name, rest) {
        ("focus-follows-mouse", [value]) => {
            behavior.focus_follows_mouse = match value.as_str() {
                "on" => true,
                "off" => false,
                other => return Err(format!("{other} is not on or off")),
            };
            Ok(())
        }
        ("primary-selection", [value]) => {
            behavior.primary_selection_off = match value.as_str() {
                "on" => false,
                "off" => true,
                other => return Err(format!("{other} is not on or off")),
            };
            Ok(())
        }
        ("workspace", [number, word, screen]) if word == "output" => {
            let number = workspace(number)?;
            let screen = connector(screen)?;
            behavior.homes.retain(|(known, _)| *known != number);
            behavior.homes.push((number, screen));
            Ok(())
        }
        ("workspace", _) => Err("workspace is: workspace N output NAME".to_owned()),
        (name, _) => Err(format!("{name} takes one value, on or off")),
    }
}

#[cfg(test)]
mod tests;
