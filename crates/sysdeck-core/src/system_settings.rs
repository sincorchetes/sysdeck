//! What the user types for the name of the machine, its time zone, language and keyboard, checked
//! before anything is asked of systemd, and the time as text.
//!
//! systemd checks them again (`hostnamed`, `timedated` and `localed` refuse what they cannot
//! use), so these checks are about not sending what could never be right and about telling the
//! user in the words of the field. Nothing here touches the disk or the bus.

use std::fmt;

/// Longest name of a machine: what the kernel takes.
pub const MAX_HOSTNAME: usize = 64;
/// Longest pretty name, in bytes.
pub const MAX_PRETTY: usize = 64;
/// Longest time zone, language or keymap, in bytes.
pub const MAX_ZONE: usize = 64;
pub const MAX_LOCALE: usize = 40;
pub const MAX_KEYMAP: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingError {
    Hostname,
    Pretty,
    Zone,
    Locale,
    Keymap,
}

impl fmt::Display for SettingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Hostname => {
                "a name is up to 64 letters, digits and - in words separated by dots, none starting or ending with -"
            }
            Self::Pretty => "the pretty name is up to 64 characters with no control characters",
            Self::Zone => "a time zone looks like Europe/Madrid (letters, digits, _ + - and /)",
            Self::Locale => "a language looks like en_US.UTF-8 (or C, POSIX, C.UTF-8)",
            Self::Keymap => "a keymap is letters, digits, . _ and - (us, es, de-latin1)",
        })
    }
}

impl std::error::Error for SettingError {}

fn is_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The name of the machine, as a host name: words of letters, digits and `-`, separated by dots.
pub fn hostname(name: &str) -> Result<(), SettingError> {
    if name.is_empty() || name.len() > MAX_HOSTNAME || !name.split('.').all(is_label) {
        return Err(SettingError::Hostname);
    }
    Ok(())
}

/// The name to show people: anything printable, short.
pub fn pretty_hostname(name: &str) -> Result<(), SettingError> {
    if name.len() > MAX_PRETTY || name.chars().any(char::is_control) {
        return Err(SettingError::Pretty);
    }
    Ok(())
}

fn is_zone_word(word: &str) -> bool {
    !word.is_empty()
        && word.len() <= 32
        && !word.starts_with('.')
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-'))
}

/// A time zone by its name in the database: one to three words separated by `/`.
pub fn timezone(zone: &str) -> Result<(), SettingError> {
    let words: Vec<&str> = zone.split('/').collect();
    if zone.len() > MAX_ZONE || words.len() > 3 || !words.iter().all(|w| is_zone_word(w)) {
        return Err(SettingError::Zone);
    }
    Ok(())
}

fn is_word(text: &str, most: usize) -> bool {
    !text.is_empty() && text.len() <= most && text.chars().all(|c| c.is_ascii_alphanumeric())
}

/// A language for `LANG`: `en_US.UTF-8`, `es_ES@euro`, or `C`, `POSIX`.
pub fn locale(text: &str) -> Result<(), SettingError> {
    if text.len() > MAX_LOCALE {
        return Err(SettingError::Locale);
    }
    let (rest, modifier) = text
        .split_once('@')
        .map_or((text, None), |(r, m)| (r, Some(m)));
    let (base, charset) = rest
        .split_once('.')
        .map_or((rest, None), |(b, c)| (b, Some(c)));
    let base_ok = matches!(base, "C" | "POSIX") || {
        let (language, country) = base
            .split_once('_')
            .map_or((base, None), |(l, c)| (l, Some(c)));
        (2..=3).contains(&language.len())
            && language.chars().all(|c| c.is_ascii_lowercase())
            && country.is_none_or(|c| {
                (2..=3).contains(&c.len()) && c.chars().all(|c| c.is_ascii_uppercase())
            })
    };
    let charset_ok = charset.is_none_or(|c| {
        !c.is_empty() && c.len() <= 16 && c.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    });
    let modifier_ok = modifier.is_none_or(|m| is_word(m, 16));
    if base_ok && charset_ok && modifier_ok {
        Ok(())
    } else {
        Err(SettingError::Locale)
    }
}

/// A keymap of the console, by name.
pub fn keymap(name: &str) -> Result<(), SettingError> {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    if name.is_empty()
        || name.len() > MAX_KEYMAP
        || name.starts_with(['-', '.'])
        || !name.chars().all(plain)
    {
        return Err(SettingError::Keymap);
    }
    Ok(())
}

/// A moment, in microseconds since the epoch, as `2026-12-03 07:33:06 UTC`.
pub fn utc_text(microseconds: u64) -> String {
    let seconds = microseconds / 1_000_000;
    let (days, of_day) = (seconds / 86_400, seconds % 86_400);
    let (year, month, day) = civil_from_days(i64::try_from(days).unwrap_or(0));
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60
    )
}

/// The day, counted from 1970-01-01, of a date of the proleptic Gregorian calendar.
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = year.saturating_sub(i64::from(month <= 2));
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted_month = i64::from(month.saturating_add(9) % 12);
    let day_of_year = (shifted_month.saturating_mul(153).saturating_add(2) / 5)
        .saturating_add(i64::from(day))
        .saturating_sub(1);
    let day_of_era = year_of_era
        .saturating_mul(365)
        .saturating_add(year_of_era / 4)
        .saturating_sub(year_of_era / 100)
        .saturating_add(day_of_year);
    era.saturating_mul(146_097)
        .saturating_add(day_of_era)
        .saturating_sub(719_468)
}

/// The date of a day counted from 1970-01-01 (the proleptic Gregorian calendar).
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era = day_of_era
        .saturating_sub(day_of_era / 1460)
        .saturating_add(day_of_era / 36_524)
        .saturating_sub(day_of_era / 146_096)
        / 365;
    let days_before = year_of_era
        .saturating_mul(365)
        .saturating_add(year_of_era / 4)
        .saturating_sub(year_of_era / 100);
    let day_of_year = day_of_era.saturating_sub(days_before);
    let shifted_month = day_of_year.saturating_mul(5).saturating_add(2) / 153;
    let days_of_months = shifted_month.saturating_mul(153).saturating_add(2) / 5;
    let day =
        u32::try_from(day_of_year.saturating_sub(days_of_months).saturating_add(1)).unwrap_or(1);
    let month = u32::try_from(if shifted_month < 10 {
        shifted_month.saturating_add(3)
    } else {
        shifted_month.saturating_sub(9)
    })
    .unwrap_or(1);
    let year = year_of_era
        .saturating_add(era.saturating_mul(400))
        .saturating_add(i64::from(month <= 2));
    (year, month, day)
}

#[cfg(test)]
mod tests;
