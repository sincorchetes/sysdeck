//! The lines of the files:
//!
//! ```text
//! monitor HDMI-A-1 on mode=1920x1080@60000 side=left scale=150 now=1920x1080@60000
//! mode 1920x1080@60000
//! ```
//!
//! A `mode` line is one more mode of the monitor above it.

use crate::{Entry, MAX_MODES, MAX_MONITORS, Mode, SCALES, Side, Wish};

const MAX_NAME: usize = 32;
const HEADER: &str = "# Written by sysdeck. Changes made by hand may be lost.\n";

pub fn render(entries: &[Entry]) -> String {
    let mut text = String::from(HEADER);
    for entry in entries.iter().filter(|e| is_plain_name(&e.name)) {
        let on = if entry.wish.on { "on" } else { "off" };
        text.push_str(&format!("monitor {} {on}", entry.name));
        if let Some(mode) = entry.wish.mode {
            text.push_str(&format!(" mode={}", written(mode)));
        }
        if let Some(side) = entry.wish.side {
            text.push_str(&format!(" side={}", side.name()));
        }
        if let Some(scale) = entry.wish.scale {
            text.push_str(&format!(" scale={scale}"));
        }
        if let Some(mode) = entry.now {
            text.push_str(&format!(" now={}", written(mode)));
        }
        if let Some(scale) = entry.now_scale {
            text.push_str(&format!(" now-scale={scale}"));
        }
        text.push('\n');
        for mode in entry.modes.iter().take(MAX_MODES) {
            text.push_str(&format!("mode {}\n", written(*mode)));
        }
    }
    text
}

pub fn parse(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    // Whether the `mode` lines have a monitor to belong to.
    let mut open = false;
    for line in text.lines() {
        let mut words = line.split_ascii_whitespace();
        match words.next() {
            Some("monitor") => {
                let found = entry(words).filter(|_| entries.len() < MAX_MONITORS);
                open = found.is_some();
                entries.extend(found);
            }
            Some("mode") if open => {
                let last = entries.last_mut().filter(|e| e.modes.len() < MAX_MODES);
                if let Some((entry, mode)) = last.zip(words.next().and_then(read_mode)) {
                    entry.modes.push(mode);
                }
            }
            _ => {}
        }
    }
    entries
}

fn entry<'a>(mut words: impl Iterator<Item = &'a str>) -> Option<Entry> {
    let name = words.next().filter(|name| is_plain_name(name))?;
    let on = match words.next()? {
        "on" => true,
        "off" => false,
        _ => return None,
    };
    let mut found = Entry::wanted(
        name,
        Wish {
            on,
            ..Wish::default()
        },
    );
    for word in words {
        match word.split_once('=')? {
            ("mode", value) => found.wish.mode = Some(read_mode(value)?),
            ("side", value) => found.wish.side = Some(Side::named(value)?),
            ("now", value) => found.now = Some(read_mode(value)?),
            ("scale", value) => found.wish.scale = Some(read_scale(value)?),
            ("now-scale", value) => found.now_scale = Some(read_scale(value)?),
            _ => return None,
        }
    }
    Some(found)
}

/// A connector name that can go into a file as it is.
fn is_plain_name(name: &str) -> bool {
    (1..=MAX_NAME).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

/// A percentage within what is offered.
fn read_scale(text: &str) -> Option<u16> {
    let (smallest, largest) = (SCALES.first()?, SCALES.last()?);
    let scale = text.parse().ok()?;
    (*smallest..=*largest).contains(&scale).then_some(scale)
}

fn written(mode: Mode) -> String {
    format!("{}x{}@{}", mode.width, mode.height, mode.refresh)
}

fn read_mode(text: &str) -> Option<Mode> {
    let (width, rest) = text.split_once('x')?;
    let (height, refresh) = rest.split_once('@')?;
    let mode = Mode {
        width: width.parse().ok()?,
        height: height.parse().ok()?,
        refresh: refresh.parse().ok()?,
    };
    (mode.width > 0 && mode.height > 0 && mode.refresh > 0).then_some(mode)
}

#[cfg(test)]
mod tests;
