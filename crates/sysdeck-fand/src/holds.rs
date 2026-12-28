//! The fans that are held, and for how long. A hold is a lease: it ends by itself unless it is
//! asked for again, so a program that dies leaves the fans back under the chip's control.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::Instant,
};

use sysdeck_core::fan::{Control, HOT, LEASE, Refusal, check};

use crate::hardware::Hardware;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoldError {
    Refused(Refusal),
    Failed(String),
}

pub struct Holds<H> {
    hardware: H,
    /// When each fan held by hand is given back, by id.
    leases: Mutex<HashMap<String, Instant>>,
}

impl<H: Hardware> Holds<H> {
    pub fn new(hardware: H) -> Self {
        Self {
            hardware,
            leases: Mutex::new(HashMap::new()),
        }
    }

    /// Holds `fan` at `percent` until `now` plus the lease, if the rules let it.
    pub fn hold(&self, fan: &str, percent: u8, now: Instant) -> Result<(), HoldError> {
        let control =
            check(Control::Manual(percent), self.hardware.hottest()).map_err(HoldError::Refused)?;
        self.hardware
            .apply(fan, control)
            .map_err(HoldError::Failed)?;
        self.leases
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(fan.to_owned(), now.checked_add(LEASE).unwrap_or(now));
        Ok(())
    }

    /// Gives `fan` back to the chip. It always works: a fan is never kept for want of a reason.
    pub fn release(&self, fan: &str) -> Result<(), String> {
        let result = self.hardware.apply(fan, Control::Automatic);
        self.leases
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(fan);
        result
    }

    /// Gives back the fans whose lease is over, and all of them if the machine is hot. The ones
    /// given back are the answer.
    pub fn expire(&self, now: Instant) -> Vec<String> {
        let hot = self.hardware.hottest().is_some_and(|t| t >= HOT);
        let due: Vec<String> = self
            .leases
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(_, until)| hot || **until <= now)
            .map(|(fan, _)| fan.clone())
            .collect();
        for fan in &due {
            let _ = self.release(fan);
        }
        due
    }

    /// Gives back every fan that is held, as the service stops.
    pub fn release_all(&self) {
        let held: Vec<String> = self
            .leases
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .cloned()
            .collect();
        for fan in held {
            let _ = self.release(&fan);
        }
    }

    pub fn held(&self) -> Vec<String> {
        let mut held: Vec<String> = self
            .leases
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .cloned()
            .collect();
        held.sort();
        held
    }
}

#[cfg(test)]
mod tests;
