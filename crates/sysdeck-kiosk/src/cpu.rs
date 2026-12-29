//! The processor time this process has used, read from `/proc/self/stat`, with the time in user
//! space and the time in the kernel told apart.

use std::fs;
use std::time::Duration;

/// The clock ticks of `/proc` a second: fixed at 100 for every Linux (`USER_HZ`).
pub const TICKS_PER_SECOND: f64 = 100.0;

/// Processor time in ticks: `user` is the program's own code, `system` is the kernel working for
/// it (the ioctls, the page flips).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ticks {
    pub user: u64,
    pub system: u64,
}

impl Ticks {
    /// What was used since `before` (never negative).
    pub fn since(self, before: Self) -> Self {
        Self {
            user: self.user.saturating_sub(before.user),
            system: self.system.saturating_sub(before.system),
        }
    }
}

/// Shares of one core, in percent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Share {
    pub user: f64,
    pub system: f64,
}

impl Share {
    pub fn total(self) -> f64 {
        self.user + self.system
    }
}

/// The share of one core that `used` is, in `wall`.
pub fn share(used: Ticks, wall: Duration) -> Share {
    let wall = wall.as_secs_f64().max(f64::EPSILON);
    let percent = |ticks: u64| ticks as f64 / TICKS_PER_SECOND / wall * 100.0;
    Share {
        user: percent(used.user),
        system: percent(used.system),
    }
}

/// User and system time of this process.
pub fn ticks() -> Option<Ticks> {
    parse_stat(&fs::read_to_string("/proc/self/stat").ok()?)
}

fn parse_stat(text: &str) -> Option<Ticks> {
    // The name of the program is in parentheses and may hold spaces: count from the last one.
    let after_name = text.rsplit_once(')')?.1;
    let mut fields = after_name.split_whitespace();
    let user = fields.nth(11)?.parse().ok()?;
    let system = fields.next()?.parse().ok()?;
    Some(Ticks { user, system })
}

#[cfg(test)]
mod tests;
