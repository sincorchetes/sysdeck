//! The units of systemd as the Services panel shows them: what is listed, how it is cleaned and
//! bounded, and how what systemd lists as loaded and what it lists as installed are put
//! together. Nothing here talks to the bus.

use crate::dbus::UnitState;

/// Most units taken from systemd, whatever the machine lists.
pub const MAX_UNITS: usize = 4000;
/// Most timers taken.
pub const MAX_TIMERS: usize = 512;
const MAX_NAME: usize = 256;
const MAX_TEXT: usize = 200;

/// A unit systemd has loaded, as `ListUnits` says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub description: String,
    pub load: String,
    pub active: String,
    pub sub: String,
}

/// A service, loaded or only installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceEntry {
    pub name: String,
    pub description: String,
    pub load: String,
    pub active: UnitState,
    pub sub: String,
    /// What the unit file says about starting at boot: `enabled`, `disabled`, `static`,
    /// `masked`... (`UnitFileState`). None for a unit with no file, such as a transient one.
    pub enabled: Option<String>,
    /// Whether it belongs to the user's own manager and not to the system's.
    pub user: bool,
}

impl ServiceEntry {
    pub fn is_masked(&self) -> bool {
        self.enabled
            .as_deref()
            .is_some_and(|s| s.starts_with("masked"))
    }

    /// Whether it starts at boot by its own file (as opposed to being pulled in by another
    /// unit, or never).
    pub fn is_enabled(&self) -> bool {
        self.enabled
            .as_deref()
            .is_some_and(|s| s.starts_with("enabled"))
    }
}

/// A timer and what it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerEntry {
    pub name: String,
    pub activates: String,
    /// When it fires next and when it fired last, in microseconds since the epoch.
    pub next: Option<u64>,
    pub last: Option<u64>,
    pub user: bool,
}

/// What changes whether a unit starts at boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enablement {
    Enable,
    Disable,
    Mask,
    Unmask,
}

impl Enablement {
    pub fn name(self) -> &'static str {
        match self {
            Enablement::Enable => "enable",
            Enablement::Disable => "disable",
            Enablement::Mask => "mask",
            Enablement::Unmask => "unmask",
        }
    }

    /// Masking is the one that makes a unit impossible to start at all.
    pub fn needs_confirmation(self) -> bool {
        matches!(self, Enablement::Mask | Enablement::Disable)
    }
}

/// A unit name that is safe to hand to systemd: a service or a timer, with plain characters.
pub fn is_unit_name(name: &str) -> bool {
    let known = name.ends_with(".service") || name.ends_with(".timer");
    known
        && name.len() <= MAX_NAME
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '.' | '-' | '@' | '\\'))
}

/// A text chosen by whoever wrote a unit: control characters replaced, and bounded.
pub fn clean(text: &str) -> String {
    text.chars()
        .take(MAX_TEXT)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// The services that are loaded and those that are only installed, as one list: failed first,
/// then active ones, then the rest, each in the order of its name.
pub fn merge(listed: Vec<Listed>, files: Vec<(String, String)>) -> Vec<ServiceEntry> {
    let mut states: std::collections::HashMap<String, String> = files
        .into_iter()
        .filter_map(|(path, state)| {
            let name = path.rsplit('/').next()?.to_owned();
            (is_unit_name(&name) && name.ends_with(".service")).then_some((name, state))
        })
        .collect();
    let mut entries: Vec<ServiceEntry> = listed
        .into_iter()
        .filter(|l| is_unit_name(&l.name) && l.name.ends_with(".service"))
        .map(|l| ServiceEntry {
            enabled: states.remove(&l.name).map(|s| clean(&s)),
            user: false,
            description: clean(&l.description),
            active: UnitState::parse(&l.active),
            load: clean(&l.load),
            sub: clean(&l.sub),
            name: l.name,
        })
        .collect();
    entries.extend(states.into_iter().map(|(name, state)| ServiceEntry {
        name,
        description: String::new(),
        load: "not-loaded".into(),
        active: UnitState::Inactive,
        sub: "dead".into(),
        enabled: Some(clean(&state)),
        user: false,
    }));
    entries.sort_by(|a, b| (rank(a), &a.name).cmp(&(rank(b), &b.name)));
    entries.truncate(MAX_UNITS);
    entries
}

/// The target a machine starts into, and the one it is in now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Targets {
    pub default: String,
    pub current: Option<String>,
}

/// Which of the targets a machine reaches it is in, from the targets that are active: the
/// furthest of the usual ones (graphical, then multi-user, then rescue and emergency).
pub fn current_target(active: &[String]) -> Option<String> {
    const ORDER: [&str; 5] = [
        "graphical.target",
        "multi-user.target",
        "rescue.target",
        "emergency.target",
        "default.target",
    ];
    ORDER
        .iter()
        .find(|known| active.iter().any(|a| a == *known))
        .map(|known| (*known).to_owned())
}

fn rank(entry: &ServiceEntry) -> u8 {
    match entry.active {
        UnitState::Failed => 0,
        UnitState::Active | UnitState::Activating | UnitState::Reloading => 1,
        _ => 2,
    }
}

#[cfg(test)]
mod tests;
