//! An arrow that goes past the edge of what a screen shows: the keyboard, or the window, goes
//! to the screen that lies that way. The areas come from the compositor; the rest is decided
//! here, with the tree only, so it is tried without a display.

use sysdeck_wm_tree::{Desktop, Direction, OutputId, Rect, Refused};

use crate::neighbor::neighbor;

/// The screen that lies that way from the one with the keyboard. A mirror is no place of its
/// own, so it is not one.
pub fn screen_towards(
    desktop: &Desktop,
    areas: &[(OutputId, Rect)],
    direction: Direction,
) -> Option<OutputId> {
    let seen: Vec<(OutputId, Rect)> = areas
        .iter()
        .filter(|(id, _)| desktop.source_of(*id) == *id)
        .cloned()
        .collect();
    neighbor(&seen, desktop.focused_output(), direction)
}

/// Gives the keyboard to the screen that lies that way. False if there is none.
pub fn focus_towards(
    desktop: &mut Desktop,
    areas: &[(OutputId, Rect)],
    direction: Direction,
) -> bool {
    screen_towards(desktop, areas, direction).is_some_and(|next| desktop.focus_output(next))
}

/// Moves the focused window that way; at the edge of what its screen shows, to the screen that
/// lies there, and the keyboard follows it. True if it crossed to another screen.
pub fn move_towards(
    desktop: &mut Desktop,
    areas: &[(OutputId, Rect)],
    direction: Direction,
) -> Result<bool, Refused> {
    if desktop.move_window(direction)? {
        return Ok(false);
    }
    let Some(next) = screen_towards(desktop, areas, direction) else {
        return Ok(false);
    };
    desktop.send_to_output(next);
    Ok(desktop.focus_output(next))
}

#[cfg(test)]
mod tests;
