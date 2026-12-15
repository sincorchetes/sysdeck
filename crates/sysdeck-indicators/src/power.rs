//! The power indicator: the way into the menu of the session. It reads nothing, so it has no
//! thread and no connection, and it is always there.

use sysdeck_core::bar_indicators::Indicator;

use crate::{source::Source, state::State};

pub struct Power;

impl Source for Power {
    fn indicator(&self) -> Indicator {
        Indicator::Power
    }

    fn read(&mut self) -> Option<State> {
        Some(State::Power)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_always_shown_and_says_which_indicator_it_is() {
        let mut power = Power;
        assert_eq!(power.indicator(), Indicator::Power);
        assert_eq!(power.read(), Some(State::Power));
        assert_eq!(State::Power.indicator(), Indicator::Power);
    }
}
