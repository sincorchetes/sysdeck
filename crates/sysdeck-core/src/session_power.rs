//! What the user wants done when the lid is closed, nothing happens for a while or the
//! battery runs low, and when it is time to do it.
//!
//! Nothing chosen means sysdeck leaves it as the system has it. The choices are kept in
//! `config.toml`, so they are untrusted: what is not a known action or a sensible time is
//! dropped.

use serde::{Deserialize, Serialize};

/// The charge, in percent, at which the battery counts as low.
pub const LOW_BATTERY_PERCENT: u8 = 15;
/// The longest wait that can be asked for: a day.
pub const MAX_MINUTES: u16 = 24 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Nothing,
    Suspend,
    Hibernate,
    PowerOff,
}

impl Action {
    pub const ALL: [Self; 4] = [
        Self::Nothing,
        Self::Suspend,
        Self::Hibernate,
        Self::PowerOff,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::Suspend => "suspend",
            Self::Hibernate => "hibernate",
            Self::PowerOff => "power-off",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.key() == key)
    }
}

/// Where the power comes from. A machine with no battery is always on the mains.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supply {
    Mains,
    Battery,
}

/// The choices for one supply.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    /// What closing the lid does, by the key of an [`Action`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lid: Option<String>,
    /// What is done after `idle_minutes` with no input.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle_minutes: Option<u16>,
    /// Minutes with no input after which the screen is locked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lock_minutes: Option<u16>,
    /// Minutes with no input after which the screen is dimmed; 0 is never. Unset dims
    /// [`DIM_LEAD_SECONDS`] before the lock, if there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dim_minutes: Option<u16>,
    /// What pressing the power button does, by the key of an [`Action`]; nothing ignores it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power_button: Option<String>,
}

/// How long before the screen locks it is dimmed, to say so: a few seconds in which a touch of
/// the keyboard still saves the session from being locked.
pub const DIM_LEAD_SECONDS: u32 = 30;

/// Something to do once the machine has been idle for `seconds`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdleStep {
    pub seconds: u32,
    pub then: IdleThen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleThen {
    /// Dim the screen: the lock is about to come. Activity undoes it.
    Dim,
    Lock,
    Do(Action),
}

impl Choices {
    pub fn lid_action(&self) -> Option<Action> {
        self.lid.as_deref().and_then(Action::from_key)
    }

    pub fn power_button_action(&self) -> Option<Action> {
        self.power_button.as_deref().and_then(Action::from_key)
    }

    /// What to do while idle, soonest first. Locking comes first when both are due at once, and
    /// the screen is dimmed [`DIM_LEAD_SECONDS`] before it locks.
    pub fn idle_steps(&self) -> Vec<IdleStep> {
        let lock = self.lock_minutes.map(|minutes| IdleStep {
            seconds: u32::from(minutes) * 60,
            then: IdleThen::Lock,
        });
        let act = self
            .idle
            .as_deref()
            .and_then(Action::from_key)
            .filter(|action| *action != Action::Nothing)
            .zip(self.idle_minutes)
            .map(|(action, minutes)| IdleStep {
                seconds: u32::from(minutes) * 60,
                then: IdleThen::Do(action),
            });
        let dim = self.dim_seconds(lock).map(|seconds| IdleStep {
            seconds,
            then: IdleThen::Dim,
        });
        let mut steps: Vec<_> = lock.into_iter().chain(act).chain(dim).collect();
        steps.sort_by_key(|step| step.seconds);
        steps
    }

    fn dim_seconds(&self, lock: Option<IdleStep>) -> Option<u32> {
        match self.dim_minutes {
            Some(0) => None,
            Some(minutes) => Some(u32::from(minutes) * 60),
            None => lock?.seconds.checked_sub(DIM_LEAD_SECONDS),
        }
    }

    fn sanitized(self) -> Self {
        let action = |key: Option<String>| key.filter(|k| Action::from_key(k).is_some());
        let minutes = |m: Option<u16>| m.filter(|m| (1..=MAX_MINUTES).contains(m));
        Self {
            lid: action(self.lid),
            idle: action(self.idle),
            idle_minutes: minutes(self.idle_minutes),
            lock_minutes: minutes(self.lock_minutes),
            dim_minutes: self.dim_minutes.filter(|m| *m <= MAX_MINUTES),
            power_button: action(self.power_button),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionPower {
    /// What is done when the battery becomes low.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low_battery: Option<String>,
    pub mains: Choices,
    pub battery: Choices,
}

impl SessionPower {
    pub fn on(&self, supply: Supply) -> &Choices {
        match supply {
            Supply::Mains => &self.mains,
            Supply::Battery => &self.battery,
        }
    }

    /// What to do now that the battery went from `before` to `now` percent while
    /// discharging. Only crossing the threshold counts, so it is done once.
    pub fn on_charge_change(&self, before: u8, now: u8) -> Option<Action> {
        let crossed = before > LOW_BATTERY_PERCENT && now <= LOW_BATTERY_PERCENT;
        self.low_battery
            .as_deref()
            .and_then(Action::from_key)
            .filter(|action| crossed && *action != Action::Nothing)
    }

    /// With `minutes` for each supply where no time to lock was chosen: for a desktop where
    /// nothing else would ever lock the screen.
    pub fn locking_after(mut self, minutes: Option<u16>) -> Self {
        for choices in [&mut self.mains, &mut self.battery] {
            choices.lock_minutes = choices.lock_minutes.or(minutes);
        }
        self.sanitized()
    }

    pub fn is_unset(&self) -> bool {
        *self == Self::default()
    }

    pub fn sanitized(self) -> Self {
        Self {
            low_battery: self.low_battery.filter(|k| Action::from_key(k).is_some()),
            mains: self.mains.sanitized(),
            battery: self.battery.sanitized(),
        }
    }
}

#[cfg(test)]
mod tests;
