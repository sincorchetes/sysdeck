//! The notifier of cupsd on the **system** bus, listened to and never answered: a signal is only
//! a reason to read again. Its text is chosen by a user or a printer, so its body is **not even
//! read**, and a flood of signals is one reason, because [`Notify`] holds one.

use std::{num::NonZeroUsize, sync::Arc};

use futures_util::StreamExt;
use tokio::sync::Notify;
use zbus::{Connection, MatchRule, MessageStream, message::Type};

pub const INTERFACE: &str = "org.cups.cupsd.Notifier";
/// The signals that wait to be read; the rest are dropped by the bus library.
const QUEUED: usize = 8;

/// Wakes `wake` at each signal of the notifier. Ends if the system bus goes away.
pub async fn listen(wake: Arc<Notify>) -> zbus::Result<()> {
    let connection = Connection::system().await?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(INTERFACE)
        .build()?;
    let mut signals =
        MessageStream::for_match_rule(rule, &connection, NonZeroUsize::new(QUEUED)).await?;
    while signals.next().await.is_some() {
        wake.notify_one();
    }
    Ok(())
}
