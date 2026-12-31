//! The menu of the clipboard indicator (right click): the last entries of the history, newest
//! first, then *Pause*, *Clear the history*. Choosing an entry puts it back on the clipboard.
//! What the history keeps is read from `sysdeck-clipboardd`, which tells it to the bar because the
//! bar is one of the programs where the user acts; an entry is pinned by its id, never by its
//! place in the list now.

use futures_lite::future::block_on;
use rust_i18n::t;
use sysdeck_core::{
    clipboard::{ClipboardProxy, Row, of_session},
    clipboard_settings::DEFAULT_SHOWN,
    config::Store,
};
use sysdeck_tray::Entry;
use zbus::Connection;

use super::entries::{entry, root_of, separator, short};
use crate::menu::Pins;

/// The first of the entries of the history, numbered in the order they were seen.
const FIRST_ENTRY: i32 = 100;
pub const PAUSE: i32 = 1;
pub const CLEAR: i32 = 2;

/// The menu for `rows` (newest first) and whether the history is paused, and the ids that the
/// entries stand for.
pub fn build(rows: &[Row], paused: bool) -> (Entry, Pins) {
    let mut entries = Vec::new();
    if rows.is_empty() {
        entries.push(Entry {
            enabled: false,
            ..entry(0, t!("bar.clipboard_empty").into_owned())
        });
    }
    let mut ids = Vec::new();
    for (place, (id, label, _)) in rows.iter().enumerate() {
        entries.push(entry(FIRST_ENTRY + place as i32, short(label)));
        ids.push(id.to_string());
    }
    entries.push(separator());
    let pause = if paused {
        t!("bar.clipboard_resume")
    } else {
        t!("bar.clipboard_pause")
    };
    entries.push(entry(PAUSE, pause.into_owned()));
    entries.push(Entry {
        enabled: !rows.is_empty(),
        ..entry(CLEAR, t!("bar.clipboard_clear").into_owned())
    });
    (root_of(entries), Pins::Names(ids))
}

/// The menu as it is now, with as many entries as the user chose (ten if nothing was), or `None`
/// when the service does not answer.
pub fn read() -> Option<(Entry, Pins)> {
    let shown =
        Store::of_user().map_or(DEFAULT_SHOWN, |store| store.load().config.clipboard.shown());
    block_on(async { read_on(&of_session(|| {}).await.ok()?, shown).await })
}

/// The menu as it is on `connection`, listing the newest `shown` entries.
pub async fn read_on(connection: &Connection, shown: usize) -> Option<(Entry, Pins)> {
    let proxy = ClipboardProxy::new(connection).await.ok()?;
    let rows = proxy.list(u32::try_from(shown).ok()?).await.ok()?;
    let paused = proxy.paused().await.ok()?;
    Some(build(&rows, paused))
}

/// What an entry of the menu asks the history to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Select(u64),
    TogglePause,
    Clear,
}

/// What the entry `id` is, among those `pins` were made for.
pub fn action_of(id: i32, pins: &Pins) -> Option<Action> {
    match id {
        PAUSE => Some(Action::TogglePause),
        CLEAR => Some(Action::Clear),
        _ => {
            let Pins::Names(ids) = pins else {
                return None;
            };
            let place = usize::try_from(id.checked_sub(FIRST_ENTRY)?).ok()?;
            ids.get(place)?.parse().ok().map(Action::Select)
        }
    }
}

/// The entry `id` was chosen. Says whether something was done.
pub fn click(id: i32, pins: &Pins) -> bool {
    block_on(async {
        match of_session(|| {}).await {
            Ok(connection) => click_on(&connection, id, pins).await,
            Err(_) => false,
        }
    })
}

/// The entry `id` was chosen, on `connection`.
pub async fn click_on(connection: &Connection, id: i32, pins: &Pins) -> bool {
    let Some(action) = action_of(id, pins) else {
        return false;
    };
    let Ok(proxy) = ClipboardProxy::new(connection).await else {
        return false;
    };
    let done = match action {
        Action::Select(id) => proxy.select(id).await,
        Action::Clear => proxy.clear().await,
        Action::TogglePause => match proxy.paused().await {
            Ok(paused) => proxy.set_paused(!paused).await,
            Err(error) => Err(error),
        },
    };
    done.is_ok()
}

#[cfg(test)]
mod tests;
