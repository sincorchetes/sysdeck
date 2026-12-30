//! A while of quiet after the user said no to opening the keyring (finding A-35 of the audit of
//! 2026-12-29).
//!
//! A program of the session asks the keyring to open through the Secret Service (`Unlock`, or any
//! call that needs the vault), and the window that asks for the password comes up. Who may not
//! use the keyring is written inside the vault, so a program marked "never" cannot be told before
//! the vault is open; and so any program could bring the window up again and again, a moment after
//! the user closed it, until the user typed the password to make it stop. Once the user closes the
//! window (or gets the password wrong every time), the Secret Service does not ask again for a
//! while: the programs are told that the keyring stays locked. The panel of the keyring, which the
//! user opens, is not held back by this.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use crate::{
    prompt::{self, Prompter, Refused},
    shared::Shared,
};

/// How long the Secret Service does not ask again after the user said no.
pub const QUIET: Duration = Duration::from_secs(30);

/// When the user last said no to opening the keyring.
#[derive(Default)]
pub struct Calm(Mutex<Option<Instant>>);

impl Calm {
    /// Whether the user may be asked at `now`.
    pub fn may_ask(&self, now: Instant) -> bool {
        let said_no = *self.0.lock().unwrap_or_else(PoisonError::into_inner);
        said_no.is_none_or(|at| now.saturating_duration_since(at) >= QUIET)
    }

    /// The user said no at `now`.
    pub fn said_no(&self, now: Instant) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(now);
    }
}

/// Opens the keyring by asking the user, for a program of the Secret Service: not while the
/// user said no a moment ago, and a no is remembered.
pub async fn unlock_for_a_program(
    shared: &Arc<Shared>,
    prompter: &dyn Prompter,
) -> Result<bool, Refused> {
    if !shared.calm.may_ask(Instant::now()) {
        eprintln!("sysdeck-keyringd: the user said no a moment ago: nobody is asked");
        return Err(Refused::Cancelled);
    }
    let opened = prompt::unlock(shared, prompter).await;
    if matches!(opened, Err(Refused::Cancelled | Refused::TooManyTries)) {
        shared.calm.said_no(Instant::now());
    }
    opened
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn after_a_no_nobody_is_asked_for_a_while() {
        let calm = Calm::default();
        let start = Instant::now();
        assert!(calm.may_ask(start));
        calm.said_no(start);
        assert!(!calm.may_ask(start));
        assert!(!calm.may_ask(start + QUIET - Duration::from_millis(1)));
        assert!(calm.may_ask(start + QUIET));
    }
}
