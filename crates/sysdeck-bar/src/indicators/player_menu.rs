//! The media player indicator. The menu (right click) offers play or pause, stop and a step of
//! ten seconds back or forward, to the player that was the one to act on when the menu was built
//! (it is pinned by its bus name: a choice never lands on another player). A left click opens the
//! player: its window is given the focus by the compositor (a request in the folder of the
//! session, as the recording ones are) or, if it has none, the player is asked to raise itself.
//! What a player says about itself is untrusted: `sysdeck-mpris` has cleaned and bounded it.

use std::thread;

use rust_i18n::t;
use sysdeck_monitors::record::{self, Window};
use sysdeck_monitors::{Folders, focus};
use sysdeck_mpris::{Player, Status, blocking};
use sysdeck_tray::Entry;

use super::entries::{entry, root_of, separator, short};
use crate::menu::Pins;

const PLAY_PAUSE: i32 = 1;
const STOP: i32 = 2;
const BACK: i32 = 3;
const FORWARD: i32 = 4;
const OPEN: i32 = 5;

/// How far one step seeks, in microseconds.
const STEP: i64 = 10_000_000;

/// What opening a player does.
#[derive(Debug, PartialEq, Eq)]
enum Opening {
    /// Its window is given the focus: this is the identifier the compositor knows it by.
    Focus(String),
    /// It has no window the compositor lists: it is asked to raise itself.
    Raise,
    Nothing,
}

/// A window belongs to a player when its application id is the desktop entry the player says,
/// or the name it gives itself, with no regard to case. A window with no application id
/// belongs to none.
fn opening(player: &Player, windows: &[Window]) -> Opening {
    let names = [player.desktop_entry.as_deref(), Some(&*player.identity)];
    let found = windows.iter().find(|window| {
        !window.app_id.is_empty()
            && names
                .iter()
                .flatten()
                .any(|name| name.eq_ignore_ascii_case(&window.app_id))
    });
    match found {
        Some(window) => Opening::Focus(window.id.clone()),
        None if player.can_raise => Opening::Raise,
        None => Opening::Nothing,
    }
}

fn disabled(mut entry: Entry, enabled: bool) -> Entry {
    entry.enabled = enabled;
    entry
}

/// What the player is called and what it plays, as a line that cannot be chosen.
fn heading(player: &Player) -> Entry {
    let label = match &player.song {
        Some(song) if song.artists.is_empty() => short(&song.title),
        Some(song) => short(&format!("{} — {}", song.title, song.artists)),
        None => short(&player.identity),
    };
    disabled(entry(0, label), false)
}

/// The menu of `player`, and the name its entries are pinned to.
pub fn build(player: &Player) -> (Entry, Pins) {
    let toggle = if player.status == Status::Playing {
        t!("bar.player_pause")
    } else {
        t!("bar.player_play")
    };
    let control = player.can_control;
    let root = root_of(vec![
        heading(player),
        separator(),
        disabled(entry(PLAY_PAUSE, toggle.into_owned()), control),
        disabled(
            entry(STOP, t!("bar.player_stop").into_owned()),
            control && player.status != Status::Stopped,
        ),
        disabled(
            entry(BACK, t!("bar.player_back").into_owned()),
            player.can_seek,
        ),
        disabled(
            entry(FORWARD, t!("bar.player_forward").into_owned()),
            player.can_seek,
        ),
        separator(),
        entry(
            OPEN,
            t!("bar.player_open", name = short(&player.identity)).into_owned(),
        ),
    ]);
    (root, Pins::Names(vec![player.name.clone()]))
}

/// The menu of the player to act on, or `None` when there is none.
pub fn read() -> Option<(Entry, Pins)> {
    let player = blocking::best_player().ok().flatten()?;
    Some(build(&player))
}

/// Opens the player the bus name `name` stands for, if it is still there.
fn open_named(name: &str) -> bool {
    let players = blocking::players().unwrap_or_default();
    players
        .iter()
        .find(|player| player.name == name)
        .is_some_and(open)
}

fn open(player: &Player) -> bool {
    let folders = Folders::of_session();
    let windows = folders.as_ref().map(record::windows).unwrap_or_default();
    match (opening(player, &windows), folders) {
        (Opening::Focus(id), Some(folders)) => focus::ask(&folders, &id).is_ok(),
        (Opening::Raise, _) => blocking::raise(&player.name).is_ok(),
        _ => false,
    }
}

/// A left click on the icon: opens the player to act on, on a thread of its own because it asks
/// the bus.
pub fn open_best() {
    thread::spawn(|| {
        if let Some(player) = blocking::best_player().ok().flatten() {
            open(&player);
        }
    });
}

/// A middle click: the player to act on plays or pauses. Says whether it was done.
pub fn toggle() -> bool {
    blocking::best_player()
        .ok()
        .flatten()
        .is_some_and(|player| blocking::play_pause(&player.name).is_ok())
}

/// The entry `id` was chosen. Says whether something was done.
pub fn click(id: i32, pins: &Pins) -> bool {
    let Pins::Names(names) = pins else {
        return false;
    };
    let Some(name) = names.first() else {
        return false;
    };
    match id {
        PLAY_PAUSE => blocking::play_pause(name).is_ok(),
        STOP => blocking::stop(name).is_ok(),
        BACK => blocking::seek(name, -STEP).is_ok(),
        FORWARD => blocking::seek(name, STEP).is_ok(),
        OPEN => open_named(name),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
