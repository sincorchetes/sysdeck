//! The lines the kernel writes when SELinux or AppArmor refuses (or, in permissive and complain
//! modes, would refuse) something, taken apart.
//!
//! The text is untrusted: a process can influence names and paths in it, so every value is cleaned
//! and cut, and a line that does not look right is left out, never an error.

/// Most characters of a value, and of a whole line.
const MOST_VALUE: usize = 200;
const MOST_LINE: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The access was refused.
    Denied,
    /// The access was allowed, and written down because the mode only logs (AppArmor's complain,
    /// SELinux's permissive).
    Logged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// Microseconds since the epoch.
    pub time: u64,
    pub kind: Kind,
    /// The profile (AppArmor) or the source context (SELinux).
    pub subject: String,
    /// What was tried: an operation, or the permissions and the class.
    pub action: String,
    /// What it was tried on.
    pub object: String,
    pub comm: String,
    pub pid: Option<u32>,
    /// The whole line, cleaned and cut.
    pub message: String,
}

/// The event a line of the kernel or of `auditd` tells, or nothing if it is another thing.
pub fn parse(time: u64, line: &str) -> Option<Event> {
    let line: String = clean(line, MOST_LINE);
    let fields = fields(&line);
    let get = |key: &str| {
        fields
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| clean(v, MOST_VALUE))
    };
    let (kind, subject, action, object) = if let Some(verdict) = get("apparmor") {
        let kind = match verdict.as_str() {
            "DENIED" => Kind::Denied,
            "ALLOWED" => Kind::Logged,
            _ => return None,
        };
        let object = get("name").or_else(|| get("class")).unwrap_or_default();
        (kind, get("profile")?, get("operation")?, object)
    } else if line.contains("avc:") && line.contains(" denied ") {
        let kind = if get("permissive").as_deref() == Some("1") {
            Kind::Logged
        } else {
            Kind::Denied
        };
        let action = format!(
            "{} {}",
            permissions(&line)?,
            get("tclass").unwrap_or_default()
        );
        let object = get("name")
            .or_else(|| get("path"))
            .or_else(|| get("tcontext"))
            .unwrap_or_default();
        (kind, get("scontext")?, action.trim().to_owned(), object)
    } else {
        return None;
    };
    Some(Event {
        time,
        kind,
        subject,
        action,
        object,
        comm: get("comm").unwrap_or_default(),
        pid: get("pid").and_then(|pid| pid.parse().ok()),
        message: line,
    })
}

/// Whether `later` (older in the journal, found after) is the same refusal as `kept`, which the
/// kernel and `auditd` both write: same thing, less than a second apart.
pub fn repeats(kept: &Event, later: &Event) -> bool {
    kept.kind == later.kind
        && kept.pid == later.pid
        && kept.subject == later.subject
        && kept.action == later.action
        && kept.object == later.object
        && kept.time.abs_diff(later.time) < 1_000_000
}

/// The permissions between the braces of an AVC line: `{ read write }`.
fn permissions(line: &str) -> Option<String> {
    let inside = line.split_once('{')?.1.split_once('}')?.0;
    let list: Vec<&str> = inside.split_whitespace().collect();
    (!list.is_empty()).then(|| list.join(","))
}

/// The `key=value` and `key="quoted value"` pairs of a line, in order.
fn fields(line: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find(|c: char| !c.is_whitespace()) {
        rest = &rest[start..];
        let token_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let Some(equals) = rest[..token_end].find('=') else {
            rest = &rest[token_end..];
            continue;
        };
        let key = &rest[..equals];
        let after = &rest[equals + 1..];
        let (value, used) = match after.strip_prefix('"') {
            Some(quoted) => match quoted.find('"') {
                Some(end) => (&quoted[..end], equals + 1 + 1 + end + 1),
                None => (quoted, rest.len()),
            },
            None => {
                let end = after.find(char::is_whitespace).unwrap_or(after.len());
                (&after[..end], equals + 1 + end)
            }
        };
        found.push((key, value));
        rest = &rest[used..];
    }
    found
}

/// Text safe to draw: control characters (escape sequences among them) replaced, and cut.
pub fn clean(text: &str, most: usize) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .take(most)
        .collect()
}

#[cfg(test)]
mod tests;
