//! A key that is held goes on being written: the compositor says how fast (`repeat_info`) and the
//! program makes the repetition, with a timer of the loop.

use std::time::Duration;

use sysdeck_wayland::reexports::calloop::timer::{TimeoutAction, Timer};
use sysdeck_wayland::reexports::calloop::{LoopHandle, RegistrationToken};
use sysdeck_wayland::seat::keyboard::RepeatInfo;

use crate::app::App;

/// The time between two repetitions, or `None` where the compositor says there is none (a rate of
/// zero).
pub(crate) fn interval(info: RepeatInfo) -> Option<Duration> {
    (info.rate > 0).then(|| Duration::from_millis(u64::from(1000 / info.rate).max(1)))
}

/// How the compositor says a key is repeated, and the key that is held.
#[derive(Default)]
pub struct Repeat {
    info: Option<RepeatInfo>,
    held: Option<(u32, RegistrationToken)>,
}

impl Repeat {
    pub fn told(&mut self, info: RepeatInfo) {
        self.info = Some(info);
    }

    /// The key `raw_code` went down and writes `bytes`: after the delay, and then at the rate, they are
    /// written again until `stop`. Where the compositor said nothing, or no repetition, it is not
    /// repeated.
    pub fn start(&mut self, events: &LoopHandle<'static, App>, raw_code: u32, bytes: Vec<u8>) {
        self.stop(events);
        let Some(info) = self.info else {
            return;
        };
        let Some(every) = interval(info) else {
            return;
        };
        let timer = Timer::from_duration(Duration::from_millis(u64::from(info.delay)));
        let token = events.insert_source(timer, move |_, (), app| {
            app.send(&bytes);
            TimeoutAction::ToDuration(every)
        });
        self.held = token.ok().map(|token| (raw_code, token));
    }

    /// The key `raw_code` was released: if it is the one that is held, it stops.
    pub fn released(&mut self, events: &LoopHandle<'static, App>, raw_code: u32) {
        if self
            .held
            .as_ref()
            .is_some_and(|(held, _)| *held == raw_code)
        {
            self.stop(events);
        }
    }

    pub fn stop(&mut self, events: &LoopHandle<'static, App>) {
        if let Some((_, token)) = self.held.take() {
            events.remove(token);
        }
    }

    /// Whether a key is being repeated.
    #[cfg(test)]
    pub fn holds(&self) -> bool {
        self.held.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_between_repetitions_is_a_thousandth_of_a_second_by_the_rate() {
        let at = |rate| interval(RepeatInfo { rate, delay: 0 });
        assert_eq!(at(0), None);
        assert_eq!(at(25), Some(Duration::from_millis(40)));
        assert_eq!(at(1), Some(Duration::from_millis(1000)));
        assert_eq!(at(1000), Some(Duration::from_millis(1)));
        assert_eq!(at(u32::MAX), Some(Duration::from_millis(1)));
    }
}
