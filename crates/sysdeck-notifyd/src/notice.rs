//! What a program asked to be shown, made safe: all of it comes from outside.

use std::collections::HashMap;
use std::time::Duration;

use sysdeck_core::config::Store;
use sysdeck_core::notifications::NotificationSettings;
use zbus::{OwnedVariant, Variant};

const MOST_APP: usize = 40;
const MOST_SUMMARY: usize = 160;
const MOST_BODY: usize = 400;
/// The bytes of a body that are looked at for tags: what is shown of it is `MOST_BODY`
/// characters, and a program may send megabytes.
const MOST_RAW_BODY: usize = 16_384;
/// The longest a notice that says a time stays.
const LONGEST: Duration = Duration::from_secs(60);
/// A notice of low urgency stays no longer than this, whatever the usual time is.
const SHORT: Duration = Duration::from_secs(3);
/// How long a notice about a level or a song stays.
const BRIEF: Duration = Duration::from_millis(1800);

/// How long a notice stays when the program leaves it to us, and how long one that would stay
/// until it is clicked does: what the user chose (`[notifications]` of `config.toml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    pub usual: Duration,
    /// `None`: until it is clicked.
    pub sticky: Option<Duration>,
}

impl Default for Timing {
    fn default() -> Self {
        Self::of(&NotificationSettings::default())
    }
}

impl Timing {
    pub fn of(settings: &NotificationSettings) -> Self {
        Self {
            usual: Duration::from_secs(settings.timeout().into()),
            sticky: settings
                .sticky_timeout()
                .map(|seconds| Duration::from_secs(seconds.into())),
        }
    }

    /// What the user chose, read again each time (a change is seen at once); the defaults if
    /// there is no file to read.
    pub fn of_user() -> Self {
        Self::from_store(Store::of_user().as_ref())
    }

    /// What a configuration says, or the defaults if there is none.
    pub fn from_store(store: Option<&Store>) -> Self {
        store.map_or_else(Self::default, |store| {
            Self::of(&store.load().config.notifications)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Urgency {
    Low,
    Normal,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub app: String,
    pub summary: String,
    pub body: String,
    pub urgency: Urgency,
    /// `None`: until it is closed.
    pub lasts: Option<Duration>,
    /// A percent to draw as a bar.
    pub level: Option<u8>,
    /// Shown for a moment in the middle, one at a time, and not kept in the pile.
    pub passing: bool,
    /// Whether the program wants to be told of a click.
    pub clickable: bool,
}

/// The arguments of `Notify` that are kept.
pub fn notice(
    app: &str,
    summary: &str,
    body: &str,
    actions: &[String],
    hints: &HashMap<String, OwnedVariant>,
    expire: i32,
    timing: Timing,
) -> Notice {
    let urgency = urgency(hints.get("urgency"));
    let level = level(hints.get("value"));
    // The hint that volume tools use so that each notice takes the place of the one before.
    let passing = hints.contains_key("x-canonical-private-synchronous");
    Notice {
        app: clean(app, MOST_APP),
        summary: clean(summary, MOST_SUMMARY),
        body: clean(&without_markup(start_of(body, MOST_RAW_BODY)), MOST_BODY),
        urgency,
        lasts: lasts(expire, urgency, passing, timing),
        level,
        passing,
        // Keys and names come in turns.
        clickable: actions.iter().step_by(2).any(|key| key == "default"),
    }
}

fn urgency(hint: Option<&OwnedVariant>) -> Urgency {
    match hint.map(|value| &**value) {
        Some(Variant::U8(0)) => Urgency::Low,
        Some(Variant::U8(2)) => Urgency::Critical,
        _ => Urgency::Normal,
    }
}

fn level(hint: Option<&OwnedVariant>) -> Option<u8> {
    match hint.map(|value| &**value) {
        Some(Variant::I32(percent)) => u8::try_from((*percent).clamp(0, 100)).ok(),
        _ => None,
    }
}

fn lasts(expire: i32, urgency: Urgency, passing: bool, timing: Timing) -> Option<Duration> {
    if passing {
        return Some(BRIEF);
    }
    // A critical one stays until it is seen, whatever it says: for the time that the user
    // chose, or until it is clicked if they chose that.
    if urgency == Urgency::Critical {
        return timing.sticky;
    }
    match u64::try_from(expire) {
        Ok(0) => timing.sticky,
        Ok(milliseconds) => Some(Duration::from_millis(milliseconds).min(LONGEST)),
        // -1: ours to choose.
        Err(_) if urgency == Urgency::Low => Some(timing.usual.min(SHORT)),
        Err(_) => Some(timing.usual),
    }
}

/// Line breaks are kept; other control characters are not, and neither are the marks that
/// turn text around.
pub fn clean(text: &str, most: usize) -> String {
    text.chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|c| *c == '\n' || !c.is_control())
        .filter(|c| !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .take(most)
        .collect()
}

/// The first `most` bytes of `text`, cut where a character ends.
fn start_of(text: &str, most: usize) -> &str {
    text.get(..text.floor_char_boundary(most)).unwrap_or(text)
}

/// Some programs send tags even when told we draw plain text. Each character is looked at
/// once: after a `<` that nothing closes, nothing later is a tag either.
fn without_markup(body: &str) -> String {
    let mut plain = String::new();
    let mut rest = body;
    let mut may_close = true;
    while let Some(open) = rest.find('<') {
        let (before, tag) = rest.split_at(open);
        plain.push_str(before);
        let is_tag = tag
            .chars()
            .nth(1)
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '/');
        let close = (is_tag && may_close).then(|| tag.find('>')).flatten();
        may_close &= !is_tag || close.is_some();
        match close {
            Some(close) => rest = tag.get(close + 1..).unwrap_or_default(),
            None => {
                plain.push('<');
                rest = tag.get(1..).unwrap_or_default();
            }
        }
    }
    plain.push_str(rest);
    plain
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests;
