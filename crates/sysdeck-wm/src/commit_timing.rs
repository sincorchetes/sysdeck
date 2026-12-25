//! `commit-timing`: a program names the time a picture is to be shown, and `sysdeck_compositor` holds its
//! commit until we say that time has come. A frame that is drawn now is shown one refresh
//! later, so what is let through when a frame goes out is what is due by then.

use std::collections::HashMap;
use std::time::Duration;

use sysdeck_compositor::output::Output;
use sysdeck_compositor::reexports::wayland_server::backend::ClientId;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::reexports::wayland_server::{Client, Resource};
use sysdeck_compositor::utils::{Clock, Monotonic, Time};
use sysdeck_compositor::wayland::commit_timing::{
    CommitTimerBarrierStateUserData, CommitTimingManagerState, Timestamp,
};
use sysdeck_compositor::wayland::compositor::SurfaceData;

use crate::state::State;
use crate::timing::lasts;

/// How far ahead a program may name a time and be waited for: a commit that names a later one
/// is let through at the pace of the screen, or a program could hold its own pictures (and
/// the memory they take) for as long as it liked.
const LONGEST_WAIT: Duration = Duration::from_secs(5);

/// When no refresh is known, a frame is taken to last this long.
const A_FRAME: Duration = Duration::from_millis(17);

impl State {
    /// Only where there is a monitor to say when, as with `presentation-time`, whose clock it
    /// uses.
    pub fn offer_commit_timing(&mut self) {
        // The global lives as long as the compositor.
        CommitTimingManagerState::new::<Self>(&self.display);
    }
}

/// The moment the frame that is sent now will be seen on a screen.
pub fn next_frame(output: &Output) -> Time<Monotonic> {
    let frame = output
        .current_mode()
        .and_then(|mode| lasts(mode.refresh))
        .unwrap_or(A_FRAME);
    let now = Duration::from(Clock::<Monotonic>::new().now());
    Time::from(now.saturating_add(frame))
}

/// Up to which time the commits of a surface are let through, given the earliest it waits
/// for: the moment of the next frame, or, for one named beyond [`LONGEST_WAIT`], that one.
fn limit(earliest: Option<Timestamp>, next: Time<Monotonic>) -> Timestamp {
    let far = Time::<Monotonic>::from(Duration::from(next).saturating_add(LONGEST_WAIT));
    match earliest {
        Some(at) if at > Timestamp::from(far) => at,
        _ => Timestamp::from(next),
    }
}

/// Lets through the commits of a surface that are due by `next`. True if some still wait.
pub fn release_due(
    surface: &WlSurface,
    states: &SurfaceData,
    next: Time<Monotonic>,
    waiting: &mut HashMap<ClientId, Client>,
) -> bool {
    let Some(timers) = states.data_map.get::<CommitTimerBarrierStateUserData>() else {
        return false;
    };
    let Ok(mut timers) = timers.lock() else {
        return false;
    };
    let limit = limit(timers.next_deadline(), next);
    if timers.signal_until(limit)
        && let Some(client) = surface.client()
    {
        waiting.insert(client.id(), client);
    }
    // Something still waits for its time: the screen goes on asking for frames until it comes.
    timers.next_deadline().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: u64) -> Time<Monotonic> {
        Time::from(Duration::from_secs(seconds))
    }

    #[test]
    fn what_is_due_by_the_next_frame_goes_and_what_is_far_ahead_goes_at_the_first_chance() {
        let next = at(100);
        let stamp = |seconds| Some(Timestamp::from(at(seconds)));
        assert_eq!(limit(None, next), Timestamp::from(next));
        assert_eq!(limit(stamp(99), next), Timestamp::from(next));
        assert_eq!(limit(stamp(103), next), Timestamp::from(next));
        assert_eq!(limit(stamp(105), next), Timestamp::from(next));
        assert_eq!(limit(stamp(106), next), Timestamp::from(at(106)));
    }
}
