//! Following the server: one connection that stays open, subscribed to what the panel shows,
//! and says when something changed. What changed is not looked at here: the panel reads
//! everything again, which keeps the two ways of learning (events and reading) from disagreeing.

use pulseaudio::protocol::{Command, SubscriptionMask};
use tokio::sync::mpsc;

use super::wire::Conn;
use crate::sound::Trouble;

/// Sends `()` for each event until the receiver is gone (`Ok`) or the connection is lost.
pub(super) fn follow(events: &mpsc::Sender<()>) -> Result<(), Trouble> {
    let mut conn = Conn::open()?;
    let mask = SubscriptionMask::SINK
        | SubscriptionMask::SOURCE
        | SubscriptionMask::SINK_INPUT
        | SubscriptionMask::CARD
        | SubscriptionMask::SERVER;
    conn.tell(&Command::Subscribe(mask))?;
    while !events.is_closed() {
        if conn.next_event()? {
            // A full queue already has a reading coming, so one more event adds nothing.
            let _ = events.try_send(());
        }
    }
    Ok(())
}
