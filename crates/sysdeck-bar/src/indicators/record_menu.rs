//! The menu of the recording indicator. Idle, it asks what to record before doing anything:
//! the screen, a part of it or a window, with the sound or without it. While recording, it
//! only offers to stop or pause. The bar starts nothing itself: it writes what the user chose
//! in the folder of the session (`sysdeck_monitors::record`) and the compositor, which has the
//! recorder and the lock, does what its keys would do.

use std::env;
use std::time::{SystemTime, UNIX_EPOCH};

use rust_i18n::t;
use sysdeck_monitors::record::Request;
use sysdeck_monitors::{Folders, capture, record};
use sysdeck_tray::Entry;

use super::entries::{entry, root_of, separator};
use crate::menu::Pins;

const STOP: i32 = 1;
const PAUSE: i32 = 2;
const SCREEN: i32 = 10;
const AREA: i32 = 11;
const WINDOW: i32 = 12;
const SCREEN_SOUND: i32 = 13;
const AREA_SOUND: i32 = 14;
const WINDOW_SOUND: i32 = 15;

/// How long a recording has gone on, as `2:05` or `1:02:05`.
pub fn elapsed(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// What a recording that began `since` and is paused or not offers, at `now`; or, with none
/// going on, what can be started.
pub fn build(going: Option<(u64, u64)>, paused: bool) -> Entry {
    let Some((since, now)) = going else {
        let choice = |id, words: &str| entry(id, t!(words).into_owned());
        return root_of(vec![
            choice(SCREEN, "bar.record_screen"),
            choice(AREA, "bar.record_area"),
            choice(WINDOW, "bar.record_window"),
            separator(),
            choice(SCREEN_SOUND, "bar.record_screen_sound"),
            choice(AREA_SOUND, "bar.record_area_sound"),
            choice(WINDOW_SOUND, "bar.record_window_sound"),
        ]);
    };
    let time = elapsed(now.saturating_sub(since));
    let pause = if paused {
        t!("bar.record_resume")
    } else {
        t!("bar.record_pause")
    };
    root_of(vec![
        entry(STOP, format!("{}  {time}", t!("bar.record_stop"))),
        entry(PAUSE, pause.into_owned()),
    ])
}

fn folders() -> Option<Folders> {
    Folders::of_user(&env::var_os("WAYLAND_DISPLAY")?)
}

fn seconds_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The menu as it is now, if this is the session of the compositor.
pub fn read() -> Option<(Entry, Pins)> {
    let folders = folders()?;
    let going = record::active_since(&folders).map(|since| (since, seconds_now()));
    Some((build(going, capture::paused(&folders)), Pins::None))
}

/// What the entry `id` asks of the recording.
pub fn request_of(id: i32) -> Option<Request> {
    Some(match id {
        STOP => Request::Stop,
        PAUSE => Request::Pause,
        SCREEN => Request::Screen { sound: false },
        AREA => Request::Area { sound: false },
        WINDOW => Request::Window { sound: false },
        SCREEN_SOUND => Request::Screen { sound: true },
        AREA_SOUND => Request::Area { sound: true },
        WINDOW_SOUND => Request::Window { sound: true },
        _ => return None,
    })
}

/// Asks the compositor for what the entry `id` says. Says whether it was asked.
pub fn click(id: i32) -> bool {
    let (Some(folders), Some(request)) = (folders(), request_of(id)) else {
        return false;
    };
    record::ask(&folders, request).is_ok()
}

#[cfg(test)]
mod tests;
