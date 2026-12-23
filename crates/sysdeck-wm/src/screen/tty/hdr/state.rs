//! The life of one output with regard to HDR: a state and a pure transition, so that it is tried as a
//! table. A refusal is final until the monitor is unplugged: there is no loop of retries, and the log
//! says it once.

/// Why the kernel or the monitor said no.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The test of the commit failed, nothing was changed.
    TestFailed,
    /// The commit that does the modeset failed.
    ModesetFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    /// As ever: the formats and the colorspace of today.
    #[default]
    Sdr,
    /// HDR is being tested and committed.
    Trying,
    Hdr,
    /// Refused until the monitor is unplugged.
    Refused(Why),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// A monitor came.
    Plugged,
    TestPassed,
    TestFailed,
    ModesetFailed,
    /// The monitor went. Its state goes with it (it is part of the `Monitor`), so no event says it today.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the state is dropped with the monitor; the row stays in the table that is tried"
        )
    )]
    Unplugged,
    /// The mode of the screen changed, so what was committed has to be tested again.
    ModeChanged,
    /// `SYSDECK_WM_HDR` went off.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the mode is read when the compositor starts and does not change while it runs"
        )
    )]
    ModeSwitchedOff,
}

/// What follows an event: the new state and what is to be done about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub state: State,
    /// Test and commit HDR on the output.
    pub try_hdr: bool,
    /// The output is in HDR (or may be) and has to be put back to SDR.
    pub put_back_to_sdr: bool,
    /// The refusal to say, once, in one line of the log.
    pub log_refusal: Option<Why>,
}

impl Step {
    const fn to(state: State) -> Self {
        Self {
            state,
            try_hdr: false,
            put_back_to_sdr: false,
            log_refusal: None,
        }
    }

    const fn trying() -> Self {
        Self {
            try_hdr: true,
            ..Self::to(State::Trying)
        }
    }

    const fn put_back() -> Self {
        Self {
            put_back_to_sdr: true,
            ..Self::to(State::Sdr)
        }
    }

    const fn refused(why: Why, put_back_to_sdr: bool) -> Self {
        Self {
            put_back_to_sdr,
            log_refusal: Some(why),
            ..Self::to(State::Refused(why))
        }
    }
}

/// The next state of an output. `wanted` is whether `wants_hdr` says `Some` for it now.
///
/// HDR is tried only when it is wanted, from `Sdr` (a monitor came, or the mode changed) or from `Hdr`
/// (a new mode needs a new test of the commit). If it is no longer wanted when the mode changes, the
/// output goes back to `Sdr`. Unplugging, and switching the mode off, take every state back to `Sdr`.
/// No other arm names `Refused`, so every other event leaves it as it is: a refusal is final until the
/// monitor is unplugged.
pub fn step(state: State, event: Event, wanted: bool) -> Step {
    use Event::{
        ModeChanged, ModeSwitchedOff, ModesetFailed, Plugged, TestFailed, TestPassed, Unplugged,
    };
    use State::{Hdr, Sdr, Trying};
    match (state, event) {
        (_, Unplugged) => Step::to(Sdr),
        (Trying | Hdr, ModeSwitchedOff) => Step::put_back(),
        (_, ModeSwitchedOff) => Step::to(Sdr),
        (Sdr, Plugged | ModeChanged) | (Hdr, ModeChanged) if wanted => Step::trying(),
        (Hdr, ModeChanged) => Step::put_back(),
        (Trying, TestPassed) => Step::to(Hdr),
        (Trying, TestFailed) => Step::refused(Why::TestFailed, false),
        (Trying, ModesetFailed) => Step::refused(Why::ModesetFailed, false),
        (Hdr, ModesetFailed) => Step::refused(Why::ModesetFailed, true),
        _ => Step::to(state),
    }
}

#[cfg(test)]
mod tests;
