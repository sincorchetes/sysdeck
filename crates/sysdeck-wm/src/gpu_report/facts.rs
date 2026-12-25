//! What is known of one graphics card, and what that means for the compositor. Nothing here
//! touches the card: the facts are gathered by the caller, so that what is concluded from them
//! can be tested with any card, and a card that is not in the machine of anyone who works on it.

use std::path::Path;

use sysdeck_compositor::backend::allocator::{Format, Fourcc, Modifier};

/// The formats the compositor draws in: all it needs to show a window and a bar.
const DRAWN_IN: [Fourcc; 2] = [Fourcc::Argb8888, Fourcc::Xrgb8888];

/// Kernel drivers and the machines the project has used, in `compositor.md`: the rest is
/// "not measured", which is what the report is for.
const MEASURED: [(&str, Option<&str>, &str); 2] = [
    ("xe", None, "Intel Arc, a laptop"),
    (
        "nvidia",
        Some("Open Kernel Module"),
        "GeForce RTX 4060 Ti, open kernel modules",
    ),
];

/// The name people know a format by, if it is one of those a window may be drawn in: the report
/// lists these and counts the rest (a card offers dozens, with the video ones among them).
pub fn known_name(format: Fourcc) -> Option<&'static str> {
    Some(match format {
        Fourcc::Argb8888 => "Argb8888",
        Fourcc::Xrgb8888 => "Xrgb8888",
        Fourcc::Abgr8888 => "Abgr8888",
        Fourcc::Xbgr8888 => "Xbgr8888",
        Fourcc::Argb2101010 => "Argb2101010",
        Fourcc::Xrgb2101010 => "Xrgb2101010",
        Fourcc::Abgr2101010 => "Abgr2101010",
        Fourcc::Xbgr2101010 => "Xbgr2101010",
        Fourcc::Abgr16161616f => "Abgr16161616f",
        Fourcc::Xbgr16161616f => "Xbgr16161616f",
        _ => return None,
    })
}

/// A format by its name, or by its four letters if it has none here.
pub fn name(format: Fourcc) -> String {
    known_name(format).map_or_else(|| format.to_string(), str::to_owned)
}

/// How a format is offered for drawing: how many modifiers, and whether one is linear.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatLine {
    pub format: Fourcc,
    pub modifiers: usize,
    pub linear: bool,
}

/// What was found out about one card.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub node: String,
    /// The driver of the kernel, as the name of the link in `/sys`.
    pub driver: Option<String>,
    /// `Open Kernel Module` or `proprietary`, for the NVIDIA driver, which has both.
    pub flavor: Option<String>,
    pub egl_version: (i32, i32),
    pub egl_extensions: Vec<String>,
    /// How the formats it draws in are offered, one line for each.
    pub drawn: Vec<FormatLine>,
    pub textured: usize,
    pub explicit_sync: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Fine,
    /// It works, but something is slower or does not happen.
    Warn,
    /// The compositor cannot work on it as it is.
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub level: Level,
    pub text: String,
}

/// Groups what a card draws in by format: how many modifiers, and whether one is linear.
pub fn summarize(formats: impl IntoIterator<Item = Format>) -> Vec<FormatLine> {
    let mut lines: Vec<FormatLine> = Vec::new();
    for Format { code, modifier } in formats {
        let at = match lines.iter().position(|line| line.format == code) {
            Some(at) => at,
            None => {
                lines.push(FormatLine {
                    format: code,
                    modifiers: 0,
                    linear: false,
                });
                lines.len().saturating_sub(1)
            }
        };
        if let Some(line) = lines.get_mut(at) {
            line.modifiers = line.modifiers.saturating_add(1);
            line.linear |= modifier == Modifier::Linear;
        }
    }
    lines.sort_by_key(|line| line.format as u32);
    lines
}

/// The name of a kernel driver from where the link `device/driver` of the card in `/sys` points.
pub fn driver_of(link: &Path) -> Option<String> {
    link.file_name()?.to_str().map(str::to_owned)
}

/// `Open Kernel Module` or `proprietary` from the first line of `/proc/driver/nvidia/version`.
pub fn nvidia_flavor(first_line: &str) -> &'static str {
    if first_line.contains("Open Kernel Module") {
        "Open Kernel Module"
    } else {
        "proprietary"
    }
}

fn has(facts: &Facts, extension: &str) -> bool {
    facts.egl_extensions.iter().any(|name| name == extension)
}

fn finding(level: Level, text: impl Into<String>) -> Finding {
    Finding {
        level,
        text: text.into(),
    }
}

/// What the compositor needs of the card, and whether it has it.
pub fn findings(facts: &Facts) -> Vec<Finding> {
    let mut found = Vec::new();
    for wanted in DRAWN_IN {
        match facts.drawn.iter().find(|line| line.format == wanted) {
            None => found.push(finding(
                Level::Missing,
                format!(
                    "cannot draw in {}, which windows and the bar need",
                    name(wanted)
                ),
            )),
            Some(line) if line.modifiers == 1 && line.linear => found.push(finding(
                Level::Warn,
                format!(
                    "{} only linear: programs would share slow buffers",
                    name(wanted)
                ),
            )),
            Some(line) => found.push(finding(
                Level::Fine,
                format!("{}: {} modifiers", name(wanted), line.modifiers),
            )),
        }
    }
    for (name, why) in [
        (
            "EGL_EXT_image_dma_buf_import_modifiers",
            "buffers of programs are taken with their layout",
        ),
        (
            "EGL_ANDROID_native_fence_sync",
            "the card can be waited for without stopping the compositor",
        ),
    ] {
        let level = if has(facts, name) {
            Level::Fine
        } else {
            Level::Warn
        };
        found.push(finding(level, format!("{name}: {why}")));
    }
    let (level, text) = if facts.explicit_sync {
        (Level::Fine, "explicit sync can be offered to programs")
    } else {
        (Level::Warn, "no explicit sync: programs wait as they did")
    };
    found.push(finding(level, text));
    found
}

/// The machine the project has measured the compositor on with this driver, if there is one
/// (`compositor.md`). NVIDIA's open modules and its proprietary driver are two different things.
pub fn measured_on(facts: &Facts) -> Option<&'static str> {
    let driver = facts.driver.as_deref()?;
    MEASURED
        .iter()
        .find(|(name, flavor, _)| {
            *name == driver && flavor.is_none_or(|flavor| facts.flavor.as_deref() == Some(flavor))
        })
        .map(|(_, _, machine)| *machine)
}

#[cfg(test)]
mod tests;
