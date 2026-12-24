//! When the satellite is offered again after it stops, and when X is left to rest.

use std::time::Duration;

/// Time before listening again; each quick stop in a row doubles it.
const FIRST_DELAY: Duration = Duration::from_secs(1);
/// What a program that ran this long did well: the stops before it are forgotten.
pub(super) const HEALTHY: Duration = Duration::from_secs(60);
/// Quick stops in a row after which X rests, so a broken program does not loop.
pub(super) const GIVE_UP_AFTER: u32 = 5;
/// How long X rests: nothing listens and the programs are told no display. Then it is offered
/// again, as a new start. It is long, so a program that stops at once costs a few tries every
/// five minutes and not a loop; a game that took X down once is not left without it for the
/// rest of the session.
pub(super) const REST: Duration = Duration::from_secs(300);

/// How long to wait before offering X again and how many quick stops there are now, or
/// nothing once there are too many, which is for X to rest. `stops` are those before this one.
pub(super) fn after_stopping(ran: Duration, stops: u32) -> Option<(Duration, u32)> {
    let quick = if ran >= HEALTHY {
        0
    } else {
        stops.saturating_add(1)
    };
    if quick >= GIVE_UP_AFTER {
        return None;
    }
    let doubled = 1_u32
        .checked_shl(quick.saturating_sub(1))
        .unwrap_or(u32::MAX);
    Some((FIRST_DELAY.saturating_mul(doubled), quick))
}
