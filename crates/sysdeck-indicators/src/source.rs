//! Where an indicator reads its state. The bar knows this trait only; the readers of
//! NetworkManager, BlueZ and the sound server come later, each behind it.

use sysdeck_core::bar_indicators::Indicator;

use crate::state::State;

pub trait Source: Send {
    fn indicator(&self) -> Indicator;

    /// What the indicator shows now, or `None` when there is nothing to show (no device, no
    /// server): the bar then leaves the icon out.
    fn read(&mut self) -> Option<State>;
}

/// A source that says what it was told, for tests of the bar and of the bank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fake {
    indicator: Indicator,
    state: Option<State>,
}

impl Fake {
    pub fn new(indicator: Indicator, state: Option<State>) -> Self {
        Self { indicator, state }
    }
}

impl Source for Fake {
    fn indicator(&self) -> Indicator {
        self.indicator
    }

    fn read(&mut self) -> Option<State> {
        self.state
    }
}
