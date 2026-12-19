//! The states of a run and the one table of what may follow what. A run asks the table before it
//! moves; a move the table refuses is an internal error of the run, never a panic.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    /// The origin was read, pinned and its space checked.
    Checked,
    Snapshotted,
    Mounted,
    Copying,
    /// The copy ended and the snapshot was still valid: only this lets a run be `Done`.
    Verified,
    Unmounting,
    Removing,
    Done,
    /// Failed, and everything it owned is gone.
    Aborted,
    /// Failed or not, something it owned is still there: the journal says what.
    Dirty,
}

impl State {
    pub const ALL: [State; 11] = [
        State::Idle,
        State::Checked,
        State::Snapshotted,
        State::Mounted,
        State::Copying,
        State::Verified,
        State::Unmounting,
        State::Removing,
        State::Done,
        State::Aborted,
        State::Dirty,
    ];

    /// The table. A failure never jumps to an end: it goes through `Unmounting` and `Removing`,
    /// so that each step of the cleanup runs whatever failed before it.
    pub fn may_go(self, next: State) -> bool {
        use State::*;
        matches!(
            (self, next),
            (Idle, Checked | Aborted | Dirty)
                | (Checked, Snapshotted | Aborted | Dirty)
                | (Snapshotted, Mounted | Unmounting | Removing)
                | (Mounted, Copying | Unmounting)
                | (Copying, Verified | Unmounting)
                | (Verified, Unmounting)
                | (Unmounting, Removing | Aborted | Dirty)
                | (Removing, Done | Aborted | Dirty)
        )
    }

    pub fn is_end(self) -> bool {
        matches!(self, State::Done | State::Aborted | State::Dirty)
    }
}

/// Where a run is, and whether it ever asked for a move the table refuses.
#[derive(Debug)]
pub struct Walk {
    state: State,
    broken: bool,
}

impl Walk {
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            broken: false,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn broken(&self) -> bool {
        self.broken
    }

    /// `false` when the table refuses; the state stays and the walk is marked broken.
    pub fn to(&mut self, next: State) -> bool {
        if self.state.may_go(next) {
            self.state = next;
            true
        } else {
            self.broken = true;
            false
        }
    }
}

impl Default for Walk {
    fn default() -> Self {
        Self::new()
    }
}
