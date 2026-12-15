//! What the key of the projector does, as in Windows with Super+P: it goes through the ways of
//! using two or more screens, one after the other. The first monitor is the one the others are
//! placed by (the one built into the computer, if there is one).

use crate::{Entry, Side, wish_of, with};

/// A way of using the screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Projection {
    /// Each screen shows its own part of the desktop.
    Extend,
    /// Every other screen shows what the first one shows.
    Duplicate,
    /// Only the others are on.
    OthersOnly,
    /// Only the first is on.
    FirstOnly,
}

impl Projection {
    /// How the monitors the compositor sees are used now: `seen` is as it lists them, the first
    /// one first, with what each has on and the side it was asked for.
    pub fn of(seen: &[Entry]) -> Self {
        let Some((first, others)) = seen.split_first() else {
            return Self::Extend;
        };
        let on = |entries: &[Entry]| entries.iter().any(|entry| entry.wish.on);
        match (first.wish.on, on(others)) {
            (true, false) => Self::FirstOnly,
            (false, _) => Self::OthersOnly,
            _ if others
                .iter()
                .any(|e| e.wish.on && e.wish.side == Some(Side::Same)) =>
            {
                Self::Duplicate
            }
            _ => Self::Extend,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Extend => Self::Duplicate,
            Self::Duplicate => Self::OthersOnly,
            Self::OthersOnly => Self::FirstOnly,
            Self::FirstOnly => Self::Extend,
        }
    }

    /// What is saved of the monitors so that they are used this way: what was saved of each of
    /// those in `seen` changes in whether it is on and, for a mirror, its side; the rest stays.
    pub fn apply(self, seen: &[Entry], saved: Vec<Entry>) -> Vec<Entry> {
        let mut saved = saved;
        for (at, monitor) in seen.iter().enumerate() {
            let first = at == 0;
            let mut wish = wish_of(&saved, &monitor.name);
            wish.on = match self {
                Self::Extend | Self::Duplicate => true,
                Self::OthersOnly => !first,
                Self::FirstOnly => first,
            };
            // A mirror is the other way of using a screen: leaving it, the screen is beside.
            let mirrors = self == Self::Duplicate && !first;
            match (mirrors, wish.side) {
                (true, _) => wish.side = Some(Side::Same),
                (false, Some(Side::Same)) => wish.side = None,
                (false, _) => {}
            }
            saved = with(saved, Entry::wanted(&monitor.name, wish));
        }
        saved
    }
}

#[cfg(test)]
mod tests;
