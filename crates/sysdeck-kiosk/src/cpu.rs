//! The processor time this process has used, read from `/proc/self/stat`.

use std::fs;

/// The clock ticks of `/proc` a second: fixed at 100 for every Linux (`USER_HZ`).
pub const TICKS_PER_SECOND: f64 = 100.0;

/// User and system time of this process, in ticks.
pub fn ticks() -> Option<u64> {
    parse_stat(&fs::read_to_string("/proc/self/stat").ok()?)
}

fn parse_stat(text: &str) -> Option<u64> {
    // The name of the program is in parentheses and may hold spaces: count from the last one.
    let after_name = text.rsplit_once(')')?.1;
    let mut fields = after_name.split_whitespace();
    let user: u64 = fields.nth(11)?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    user.checked_add(system)
}

#[cfg(test)]
mod tests;
