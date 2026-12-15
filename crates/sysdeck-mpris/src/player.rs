//! One player as it says itself on the bus, and which of several to act on. Everything in it
//! came from the player, so the text is cleaned and short.

use crate::{Song, Status, clean};

/// The longest identity or desktop entry kept.
const NAME: usize = 64;

/// What one player said, read at one moment. `name` is its unique name on the bus, which is
/// what the senders address: well-known names are anybody's to take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub name: String,
    pub status: Status,
    pub song: Option<Song>,
    pub can_control: bool,
    pub can_seek: bool,
    pub can_raise: bool,
    /// What the player calls itself: one clean line, at most 64 characters.
    pub identity: String,
    /// The name of its `.desktop` file, only if it is made of `[A-Za-z0-9._-]`, 1 to 64 long.
    pub desktop_entry: Option<String>,
}

/// The identity of a player: clean and short.
pub(crate) fn identity(text: &str) -> String {
    clean(text).chars().take(NAME).collect()
}

/// A desktop entry is used to look up an icon or a file, so anything but plain name
/// characters is refused rather than repaired.
pub(crate) fn desktop_entry(text: &str) -> Option<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    let fits = (1..=NAME).contains(&text.chars().count());
    (fits && text.chars().all(plain)).then(|| text.to_owned())
}

/// How much a player is wanted: playing before paused before anything else.
fn rank(status: Status) -> u8 {
    match status {
        Status::Playing => 0,
        Status::Paused => 1,
        Status::Stopped => 2,
    }
}

/// The player to act on: the one that plays, else one that is paused, else any. Among equals the
/// first listed, which is the order in which the bus names them.
pub fn best(players: Vec<Player>) -> Option<Player> {
    players.into_iter().min_by_key(|player| rank(player.status))
}

#[cfg(test)]
pub(crate) mod tests;
