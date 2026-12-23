//! What `wm.conf` says of the swipes of the touchpad:
//!
//! ```text
//! gesture 3 up scratchpad
//! gesture 4 left exec foot
//! ungesture 3 right
//! gesture trigger threshold
//! gesture off
//! ```
//!
//! `gesture FINGERS WAY ACTION` gives a swipe of three or four fingers something to do, in place
//! of what it did; the way is `left`, `right`, `up` or `down` (where the fingers go), and the action is
//! one of the closed list of `bind`, or `exec`. `ungesture FINGERS WAY` leaves it with nothing.
//! Out of the box three fingers to the left and to the right change the workspace.
//! `gesture trigger release` (the default) does it when the fingers are lifted, `threshold` as soon as
//! the swipe has gone far enough and straight. `gesture off` leaves every swipe to the programs; a
//! `gesture` after it gives one back. The file is read in order. There are at most eight swipes
//! (two numbers of fingers by four ways), so nothing here can grow.

use sysdeck_wm_tree::Direction;

use super::verb;
use crate::swipe::{Swipes, Trigger};

/// The numbers of fingers that libinput gives a swipe of.
const FINGERS: [u32; 2] = [3, 4];

fn fingers(word: &str) -> Result<u32, String> {
    word.parse::<u32>()
        .ok()
        .filter(|fingers| FINGERS.contains(fingers))
        .ok_or_else(|| format!("{word:?} fingers: a swipe has three or four"))
}

fn way(word: &str) -> Result<Direction, String> {
    match word {
        "left" => Ok(Direction::Left),
        "right" => Ok(Direction::Right),
        "up" => Ok(Direction::Up),
        "down" => Ok(Direction::Down),
        other => Err(format!("{other:?} is not a way: left, right, up or down")),
    }
}

/// Takes a line that begins with `gesture` or `ungesture`. `commands` keeps the program of an `exec`,
/// as for a binding.
pub fn directive(
    name: &str,
    rest: &[String],
    swipes: &mut Swipes,
    commands: &mut Vec<Vec<String>>,
) -> Result<(), String> {
    match (name, rest) {
        ("gesture", [word]) if word == "off" => {
            swipes.off();
            Ok(())
        }
        ("gesture", [word, value]) if word == "trigger" => {
            swipes.set_trigger(match value.as_str() {
                "release" => Trigger::Release,
                "threshold" => Trigger::Threshold,
                other => return Err(format!("{other:?} is not release or threshold")),
            });
            Ok(())
        }
        ("gesture", [fingers_word, way_word, action @ ..]) if !action.is_empty() => {
            let (fingers, way) = (fingers(fingers_word)?, way(way_word)?);
            let action = verb::action(action, commands)?;
            swipes.bind(fingers, way, action);
            Ok(())
        }
        ("ungesture", [fingers_word, way_word]) => {
            swipes.unbind(fingers(fingers_word)?, way(way_word)?);
            Ok(())
        }
        ("ungesture", _) => Err("ungesture is: ungesture FINGERS WAY".to_owned()),
        _ => Err("gesture is: gesture FINGERS WAY ACTION, gesture trigger release|threshold or gesture off"
            .to_owned()),
    }
}

#[cfg(test)]
mod tests;
