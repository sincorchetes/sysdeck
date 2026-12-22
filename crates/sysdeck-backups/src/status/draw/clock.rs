//! Times as the panel says them: how long, how long ago and the moment.

use rust_i18n::t;

use crate::text::when;

/// How long, in the biggest unit that fits: `45 s`, `12 min`, `3 h`, `2 d`.
pub fn span(seconds: u64) -> String {
    match seconds {
        0..=59 => t!("span_seconds", n = seconds),
        60..=3599 => t!("span_minutes", n = seconds / 60),
        3600..=86_399 => t!("span_hours", n = seconds / 3600),
        _ => t!("span_days", n = seconds / 86_400),
    }
    .into_owned()
}

/// A time as it was when it was read: `-` if there is none, `3 h ago`, or that it is in the future.
pub(super) fn ago_short(time: Option<u64>, read: u64) -> String {
    match time {
        None => "-".into(),
        Some(time) if time > read => t!("in_the_future").into_owned(),
        Some(time) => t!("ago", span = span(read - time)).into_owned(),
    }
}

/// A time with its age and the moment it was, for the one that the cursor is on.
pub(super) fn moment(time: Option<u64>, read: u64) -> String {
    match time {
        None => t!("never").into_owned(),
        Some(at) => format!(
            "{} ({})",
            ago_short(Some(at), read),
            when(i64::try_from(at).unwrap_or(0))
        ),
    }
}
