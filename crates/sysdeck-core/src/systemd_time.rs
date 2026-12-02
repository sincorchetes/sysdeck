//! The two small languages of the timers of systemd, checked here before a timer is written: a
//! time span (`15min`, `1h 30min`, `2.5d`) and a calendar event (`daily`, `Mon..Fri *-*-* 08:30`).
//! The grammar follows `systemd.time(7)`. A text that passes here is one systemd takes; the
//! unit is still asked of systemd once written, so what this does not know is caught there.

const MAX_TEXT: usize = 100;

/// Units of a time span, with the seconds in each.
const UNITS: [(&str, f64); 23] = [
    ("usec", 1e-6),
    ("us", 1e-6),
    ("msec", 1e-3),
    ("ms", 1e-3),
    ("seconds", 1.0),
    ("second", 1.0),
    ("sec", 1.0),
    ("s", 1.0),
    ("minutes", 60.0),
    ("minute", 60.0),
    ("min", 60.0),
    ("m", 60.0),
    ("hours", 3600.0),
    ("hour", 3600.0),
    ("hr", 3600.0),
    ("h", 3600.0),
    ("days", 86_400.0),
    ("day", 86_400.0),
    ("d", 86_400.0),
    ("weeks", 604_800.0),
    ("week", 604_800.0),
    ("w", 604_800.0),
    ("months", 2_629_800.0),
];

/// The length of a time span in seconds, or None if it is not one. A bare number is seconds.
pub fn timespan_seconds(text: &str) -> Option<f64> {
    let text = text.trim_matches(' ');
    if text.is_empty() || text.len() > 40 || text.chars().any(char::is_control) {
        return None;
    }
    let (mut total, mut rest) = (0.0, text);
    while !rest.is_empty() {
        let digits = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(rest.len());
        let number: f64 = rest[..digits].parse().ok()?;
        rest = rest[digits..].trim_start();
        let letters = rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let unit = &rest[..letters];
        let seconds = if unit.is_empty() {
            1.0
        } else {
            unit_seconds(unit)?
        };
        total += number * seconds;
        rest = rest[letters..].trim_start();
    }
    (total.is_finite() && total > 0.0).then_some(total)
}

fn unit_seconds(unit: &str) -> Option<f64> {
    match unit {
        "M" | "month" => Some(2_629_800.0),
        "y" | "year" | "years" => Some(31_557_600.0),
        other => UNITS
            .iter()
            .find(|(name, _)| *name == other)
            .map(|(_, s)| *s),
    }
}

const SHORTCUTS: [&str; 10] = [
    "minutely",
    "hourly",
    "daily",
    "monthly",
    "weekly",
    "yearly",
    "annually",
    "quarterly",
    "semiannually",
    "semi-annually",
];

const WEEKDAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// Whether `text` is a calendar event as `OnCalendar=` takes it.
pub fn is_calendar(text: &str) -> bool {
    let text = text.trim_matches(' ');
    if text.is_empty() || text.len() > MAX_TEXT || text.chars().any(char::is_control) {
        return false;
    }
    let mut parts: Vec<&str> = text.split_whitespace().collect();
    if parts.len() > 1 && parts.last().is_some_and(|p| is_timezone(p)) {
        parts.pop();
    }
    if let [one] = parts.as_slice()
        && SHORTCUTS.contains(&one.to_ascii_lowercase().as_str())
    {
        return true;
    }
    if parts.first().is_some_and(|p| is_weekdays(p)) {
        parts.remove(0);
        if parts.is_empty() {
            return true;
        }
    }
    match parts.as_slice() {
        [one] => is_date(one) || is_time(one),
        [date, time] => is_date(date) && is_time(time),
        _ => false,
    }
}

fn is_timezone(text: &str) -> bool {
    text == "UTC"
        || (text.contains('/')
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "/_+-".contains(c)))
}

fn weekday(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.len() >= 3
        && WEEKDAYS
            .iter()
            .any(|d| *d == name || (name.len() == 3 && d.starts_with(&name)))
}

fn is_weekdays(text: &str) -> bool {
    text.split(',').all(|item| match item.split_once("..") {
        Some((from, to)) => weekday(from) && weekday(to),
        None => weekday(item),
    })
}

/// `[year-]month-day`, with `~` for counting from the end of the month.
fn is_date(text: &str) -> bool {
    let mut parts: Vec<&str> = text.split('-').collect();
    let Some(last) = parts.pop() else {
        return false;
    };
    let day = match last.split_once('~') {
        Some((month, day)) => {
            parts.push(month);
            day
        }
        None => last,
    };
    let ok = match parts.as_slice() {
        [month] => component(month, 1, 12),
        [year, month] => component(year, 1970, 2200) && component(month, 1, 12),
        _ => false,
    };
    ok && component(day, 1, 31)
}

fn is_time(text: &str) -> bool {
    let parts: Vec<&str> = text.split(':').collect();
    match parts.as_slice() {
        [hour, minute] => component(hour, 0, 23) && component(minute, 0, 59),
        [hour, minute, second] => {
            let whole = second
                .split_once('.')
                .filter(|_| !second.contains(".."))
                .map_or(*second, |(w, _)| w);
            component(hour, 0, 23) && component(minute, 0, 59) && component(whole, 0, 59)
        }
        _ => false,
    }
}

/// One field of a date or a time: `*`, numbers, ranges `a..b`, lists with `,` and steps `/n`.
fn component(text: &str, low: u32, high: u32) -> bool {
    let number = |s: &str| s.parse::<u32>().is_ok_and(|n| (low..=high).contains(&n));
    !text.is_empty()
        && text.split(',').all(|item| {
            let (base, step) = item
                .split_once('/')
                .map_or((item, None), |(b, s)| (b, Some(s)));
            let step_ok = step.is_none_or(|s| s.parse::<u32>().is_ok_and(|n| n > 0));
            let base_ok = base == "*"
                || match base.split_once("..") {
                    Some((from, to)) => number(from) && number(to),
                    None => number(base),
                };
            step_ok && base_ok
        })
}

#[cfg(test)]
mod tests;
