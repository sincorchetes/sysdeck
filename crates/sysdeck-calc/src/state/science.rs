//! What the scientific view adds to the calculator: the view itself, the unit of the angles, the
//! memory, and the bases of a whole number.

use super::Calculator;
use crate::radix::{Radix, radix};
use crate::{Angle, CalcError, display};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    Basic,
    Scientific,
}

impl View {
    pub fn toggled(self) -> Self {
        match self {
            Self::Basic => Self::Scientific,
            Self::Scientific => Self::Basic,
        }
    }
}

impl Calculator {
    pub fn view(&self) -> View {
        self.view
    }

    pub fn angle(&self) -> Angle {
        self.angle
    }

    /// `Tab`: the other view. Nothing typed or kept is lost.
    pub fn toggle_view(&mut self) {
        self.touched();
        self.view = self.view.toggled();
    }

    /// `Ctrl-T`: the next unit of the angles. It changes what `sin(90)` gives, so it also works in
    /// the basic view.
    pub fn cycle_angle(&mut self) {
        self.touched();
        self.angle = self.angle.next();
    }

    /// What is kept in the memory, shown as the user reads it, if there is something.
    pub fn memory_shown(&self) -> Option<String> {
        if self.memory == 0.0 {
            return None;
        }
        display(self.memory, self.mark)
    }

    /// `Ctrl-P`: adds the result of the line, or else the last one, to the memory.
    pub fn memory_add(&mut self) {
        self.change_memory(1.0);
    }

    /// `Ctrl-N`: takes it away.
    pub fn memory_subtract(&mut self) {
        self.change_memory(-1.0);
    }

    /// `Ctrl-K`: forgets what was kept.
    pub fn memory_clear(&mut self) {
        self.touched();
        self.memory = 0.0;
    }

    fn change_memory(&mut self, sign: f64) {
        self.touched();
        let value = self.live_value().unwrap_or(self.ans);
        let changed = self.memory + sign * value;
        if changed.is_finite() {
            self.memory = changed;
        } else {
            self.error = Some(CalcError::Overflow);
        }
    }

    /// The result of the line, or else the last one when the line is empty, in the three bases, if
    /// it is a whole number that they can tell.
    pub fn bases(&self) -> Option<Radix> {
        let value = self.live_value().or_else(|| {
            (self.input.trim().is_empty() && !self.history.is_empty()).then_some(self.ans)
        })?;
        radix(value)
    }
}
