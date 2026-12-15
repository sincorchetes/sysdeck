//! The menu of the recording indicator. Idle, it asks what to record before doing anything:
//! a screen (the one with the keyboard, or one of those there are), a part of the screen or a
//! window (the one in focus, or one of those the compositor lists), with the sound or without
//! it. While recording, it only offers to stop or pause. The bar starts nothing itself: it
//! writes what the user chose in the folder of the session (`sysdeck_monitors::record`) and the
//! compositor, which has the recorder and the lock, checks that the screen or window is still
//! there and does what its keys would do.

use std::env;
use std::time::{SystemTime, UNIX_EPOCH};

use rust_i18n::t;
use sysdeck_monitors::record::{self, Request, Window};
use sysdeck_monitors::{Folders, capture};
use sysdeck_tray::Entry;

use super::entries::{entry, root_of, separator, short};
use crate::menu::Pins;

const STOP: i32 = 1;
const PAUSE: i32 = 2;
const AREA: i32 = 10;
const AREA_SOUND: i32 = 11;
const SCREEN: i32 = 12;
const SCREEN_SOUND: i32 = 13;
const WINDOW: i32 = 14;
const WINDOW_SOUND: i32 = 15;
/// The first of the screens and windows named, by the place of each among the pins; the same
/// plus `SOUND_AFTER` is the same with the sound.
const FIRST_NAMED: i32 = 300;
const SOUND_AFTER: i32 = 1000;
/// The most screens listed.
const MOST_SCREENS: usize = 8;

/// How long a recording has gone on, as `2:05` or `1:02:05`.
pub fn elapsed(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// What can be recorded: the screens there are and the windows listed.
#[derive(Debug, Default)]
pub struct Targets {
    pub screens: Vec<String>,
    pub windows: Vec<Window>,
}

/// A submenu if there is more than the one with the keyboard or the focus to choose from; else
/// that one, directly.
fn kind(label: &str, here: (i32, &str), named: &[(i32, String)]) -> Entry {
    if named.is_empty() {
        return entry(here.0, label.to_owned());
    }
    let mut children = vec![entry(here.0, here.1.to_owned())];
    children.extend(named.iter().map(|(id, name)| entry(*id, name.clone())));
    Entry {
        children,
        ..entry(0, label.to_owned())
    }
}

/// The entries of one way of recording (with sound or without), and the pins of the screens and
/// windows in it, which are the same in both.
fn group(targets: &Targets, sound: bool) -> Vec<Entry> {
    let after = if sound { SOUND_AFTER } else { 0 };
    let (screen, area, window) = if sound {
        (SCREEN_SOUND, AREA_SOUND, WINDOW_SOUND)
    } else {
        (SCREEN, AREA, WINDOW)
    };
    let word = |plain: &str, with: &str| t!(if sound { with } else { plain }).into_owned();
    let screens = &targets.screens;
    let windows = &targets.windows;
    let named_screens: Vec<_> = (FIRST_NAMED + after..)
        .zip(screens)
        .map(|(id, name)| (id, short(name)))
        .collect();
    let first_window = FIRST_NAMED + after + i32::try_from(screens.len()).unwrap_or(0);
    let named_windows: Vec<_> = (first_window..)
        .zip(windows)
        .map(|(id, window)| (id, titled(window)))
        .collect();
    vec![
        kind(
            &word("bar.record_screen", "bar.record_screen_sound"),
            (screen, &t!("bar.record_this_screen")),
            if screens.len() > 1 {
                &named_screens
            } else {
                &[]
            },
        ),
        entry(area, word("bar.record_area", "bar.record_area_sound")),
        kind(
            &word("bar.record_window", "bar.record_window_sound"),
            (window, &t!("bar.record_focused_window")),
            &named_windows,
        ),
    ]
}

/// What a window is called in the menu: its title, or that it has none.
fn titled(window: &Window) -> String {
    if window.title.is_empty() {
        t!("bar.record_untitled").into_owned()
    } else {
        short(&window.title)
    }
}

/// What a recording that began `since` and is paused or not offers, at `now`; or, with none
/// going on, what can be started. The pins say what the entries that name a screen or a
/// window stand for, in the order of the screens and then the windows.
pub fn build(going: Option<(u64, u64)>, paused: bool, targets: &Targets) -> (Entry, Pins) {
    let Some((since, now)) = going else {
        let mut children = group(targets, false);
        children.push(separator());
        children.extend(group(targets, true));
        let pins = targets
            .screens
            .iter()
            .map(|name| format!("screen:{name}"))
            .chain(targets.windows.iter().map(|w| format!("window:{}", w.id)))
            .collect();
        return (root_of(children), Pins::Names(pins));
    };
    let time = elapsed(now.saturating_sub(since));
    let pause = if paused {
        t!("bar.record_resume")
    } else {
        t!("bar.record_pause")
    };
    let root = root_of(vec![
        entry(STOP, format!("{}  {time}", t!("bar.record_stop"))),
        entry(PAUSE, pause.into_owned()),
    ]);
    (root, Pins::None)
}

fn folders() -> Option<Folders> {
    Folders::of_user(&env::var_os("WAYLAND_DISPLAY")?)
}

fn seconds_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The screens the compositor says it has, those that are on first; a few at most.
fn screens(folders: &Folders) -> Vec<String> {
    sysdeck_monitors::read(&folders.seen())
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| entry.now.is_some())
        .map(|entry| entry.name)
        .filter(|name| record::is_output_name(name))
        .take(MOST_SCREENS)
        .collect()
}

/// The menu as it is now, if this is the session of the compositor.
pub fn read() -> Option<(Entry, Pins)> {
    let folders = folders()?;
    let going = record::active_since(&folders).map(|since| (since, seconds_now()));
    let targets = Targets {
        screens: screens(&folders),
        windows: record::windows(&folders),
    };
    Some(build(going, capture::paused(&folders), &targets))
}

/// What the entry `pin` names, as a screen or a window, with the sound or not.
fn named(pin: &str, sound: bool) -> Option<Request> {
    if let Some(output) = pin.strip_prefix("screen:") {
        return record::is_output_name(output).then(|| Request::Screen {
            sound,
            output: Some(output.to_owned()),
        });
    }
    let id = pin.strip_prefix("window:")?;
    record::is_window_id(id).then(|| Request::Window {
        sound,
        id: Some(id.to_owned()),
    })
}

/// What the entry `id` asks of the recording, the pins being what the menu was built with.
pub fn request_of(id: i32, pins: &Pins) -> Option<Request> {
    Some(match id {
        STOP => Request::Stop,
        PAUSE => Request::Pause,
        SCREEN | SCREEN_SOUND => Request::Screen {
            sound: id == SCREEN_SOUND,
            output: None,
        },
        AREA | AREA_SOUND => Request::Area {
            sound: id == AREA_SOUND,
        },
        WINDOW | WINDOW_SOUND => Request::Window {
            sound: id == WINDOW_SOUND,
            id: None,
        },
        FIRST_NAMED.. => {
            let Pins::Names(pins) = pins else {
                return None;
            };
            let sound = id >= FIRST_NAMED + SOUND_AFTER;
            let at =
                usize::try_from(id - FIRST_NAMED - if sound { SOUND_AFTER } else { 0 }).ok()?;
            return named(pins.get(at)?, sound);
        }
        _ => return None,
    })
}

/// Asks the compositor for what the entry `id` says. Says whether it was asked.
pub fn click(id: i32, pins: &Pins) -> bool {
    let (Some(folders), Some(request)) = (folders(), request_of(id, pins)) else {
        return false;
    };
    record::ask(&folders, &request).is_ok()
}

#[cfg(test)]
mod tests;
