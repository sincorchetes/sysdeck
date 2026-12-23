//! The lines of the files:
//!
//! ```text
//! monitor HDMI-A-1 on size=1920x1080 rate=60000 side=left scale=150 now=1920x1080@60000
//! mode 1920x1080@60000
//! ```
//!
//! A `mode` line is one more mode of the monitor above it.

use crate::{Entry, MAX_MODES, MAX_MONITORS, Mode, ROTATIONS, SCALES, Side, Wish};

const MAX_NAME: usize = 32;
const HEADER: &str = "# Written by sysdeck. Changes made by hand may be lost.\n";

pub fn render(entries: &[Entry]) -> String {
    let mut text = String::from(HEADER);
    for entry in entries.iter().filter(|e| is_plain_name(&e.name)) {
        let on = if entry.wish.on { "on" } else { "off" };
        text.push_str(&format!("monitor {} {on}", entry.name));
        if let Some((width, height)) = entry.wish.size {
            text.push_str(&format!(" size={width}x{height}"));
        }
        if let Some(rate) = entry.wish.rate {
            text.push_str(&format!(" rate={rate}"));
        }
        if let Some(side) = entry.wish.side {
            text.push_str(&format!(" side={}", side.name()));
        }
        if let Some(scale) = entry.wish.scale {
            text.push_str(&format!(" scale={scale}"));
        }
        if let Some(rotation) = entry.wish.rotation {
            text.push_str(&format!(" rotation={rotation}"));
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
        let (key, value) = word.split_once('=')?;
        set(&mut found, key, value)?;
    }
    Some(found)
}

/// One `key=value` of a monitor; `None` if it makes no sense.
fn set(found: &mut Entry, key: &str, value: &str) -> Option<()> {
    match key {
        // What was written before the rate was a choice of its own.
        "mode" => {
            let mode = read_mode(value)?;
            found.wish.size = Some((mode.width, mode.height));
            found.wish.rate = Some(mode.refresh);
        }
        "size" => found.wish.size = Some(read_size(value)?),
        "rate" => found.wish.rate = Some(read_rate(value)?),
        "side" => found.wish.side = Some(Side::named(value)?),
        "rotation" => found.wish.rotation = Some(read_rotation(value)?),
        "now" => found.now = Some(read_mode(value)?),
        "scale" => found.wish.scale = Some(read_scale(value)?),
        "now-scale" => found.now_scale = Some(read_scale(value)?),
        _ => return None,
    }
    Some(())
}

/// A connector name that can go into a file as it is.
pub(crate) fn is_plain_name(name: &str) -> bool {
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

/// One of the turns that are offered.
fn read_rotation(text: &str) -> Option<u16> {
    let turn = text.parse().ok()?;
    ROTATIONS.contains(&turn).then_some(turn)
}

/// `1920x1080`.
fn read_size(text: &str) -> Option<(u16, u16)> {
    let (width, height) = text.split_once('x')?;
    let size = (width.parse().ok()?, height.parse().ok()?);
    (size.0 > 0 && size.1 > 0).then_some(size)
}

/// In thousandths of a hertz, up to a thousand hertz.
fn read_rate(text: &str) -> Option<u32> {
    let rate = text.parse().ok()?;
    (1..=1_000_000).contains(&rate).then_some(rate)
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
