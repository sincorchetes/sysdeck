//! What the panel asks of the history, and what it learns of it.

use sysdeck_core::clipboard::{ClipboardProxy, Row};
use zbus::Connection;

/// The history as the service tells it: the newest entries and whether it is paused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub rows: Vec<Row>,
    pub paused: bool,
}

/// What the user asked for. Entries are pinned by the id they were seen with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Refresh,
    Select(u64),
    Delete(u64),
    Clear,
    Pause(bool),
}

/// How many entries the panel asks for: the most the service gives.
pub const MOST: u32 = 100;

/// What the service answered: whether the action was done, then the history as it is now, or
/// `None` when the service does not run.
#[derive(Debug)]
pub struct Answer {
    pub done: Option<bool>,
    pub now: Option<Snapshot>,
}

pub async fn run(connection: &Connection, act: Act) -> Answer {
    let Ok(proxy) = ClipboardProxy::new(connection).await else {
        return Answer {
            done: None,
            now: None,
        };
    };
    let done = match act {
        Act::Refresh => None,
        Act::Select(id) => Some(proxy.select(id).await.is_ok()),
        Act::Delete(id) => Some(proxy.delete(id).await.is_ok()),
        Act::Clear => Some(proxy.clear().await.is_ok()),
        Act::Pause(on) => Some(proxy.set_paused(on).await.is_ok()),
    };
    let now = match (proxy.list(MOST).await, proxy.paused().await) {
        (Ok(rows), Ok(paused)) => Some(Snapshot { rows, paused }),
        _ => None,
    };
    Answer { done, now }
}

#[cfg(test)]
mod tests;
