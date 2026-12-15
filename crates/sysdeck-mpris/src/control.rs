//! What a sender does, apart from the bus: read the player again, check it can do what is asked,
//! and only then send, to that one player. The bus is a trait so a fake can stand in for it.

use crate::Player;

/// The most a seek may move, either way, in microseconds.
pub(crate) const MOST_SEEK: i64 = 60_000_000;

/// Why nothing was sent, or why it is not known to have arrived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The player is not on the bus any more, or does not answer as a player.
    Gone,
    /// The player says it cannot be controlled.
    CannotControl,
    /// The player says it cannot seek.
    CannotSeek,
    /// The player says it cannot be brought to the front.
    CannotRaise,
    /// The player did not answer in time.
    TimedOut,
    /// The bus failed; what it said, as one clean line.
    Bus(String),
}

/// What is sent to a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Command {
    PlayPause,
    Stop,
    Seek(i64),
    Raise,
}

/// The bus, as far as the players are concerned.
pub(crate) trait Bus {
    /// The unique names that own a player name, at most 16, each once.
    async fn owners(&self) -> Result<Vec<String>, Error>;
    /// What the player with this unique name says now.
    async fn read(&self, owner: &str) -> Result<Player, Error>;
    /// Sends to the player with this unique name, and to no other.
    async fn send(&self, owner: &str, command: Command) -> Result<(), Error>;
}

/// Every player that answers; one that does not is left out.
pub(crate) async fn players_on(bus: &impl Bus) -> Result<Vec<Player>, Error> {
    let mut players = Vec::new();
    for owner in bus.owners().await? {
        if let Ok(player) = bus.read(&owner).await {
            players.push(player);
        }
    }
    Ok(players)
}

/// Reads the player again right before acting: what was seen a moment ago may have changed.
pub(crate) async fn act_on(bus: &impl Bus, name: &str, command: Command) -> Result<(), Error> {
    let player = bus.read(name).await?;
    let command = match command {
        Command::Seek(offset) => Command::Seek(offset.clamp(-MOST_SEEK, MOST_SEEK)),
        other => other,
    };
    match command {
        Command::PlayPause | Command::Stop => require(player.can_control, Error::CannotControl)?,
        Command::Seek(_) => require(player.can_seek, Error::CannotSeek)?,
        Command::Raise => require(player.can_raise, Error::CannotRaise)?,
    }
    bus.send(name, command).await
}

fn require(capable: bool, otherwise: Error) -> Result<(), Error> {
    if capable { Ok(()) } else { Err(otherwise) }
}

#[cfg(test)]
mod tests;
