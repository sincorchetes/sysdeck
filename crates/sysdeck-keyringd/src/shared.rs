//! What the service and the things that lock it share: the state, and the time it may sit
//! unused.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use tokio::sync::{Notify, oneshot};

use crate::state::{self, State};

pub struct Shared {
    state: Mutex<State>,
    /// How long it may sit unused before it locks by itself; `None` is never.
    pub idle: Option<Duration>,
    /// Told when the vault is unlocked, so the wait for the idle time starts.
    pub woke: Notify,
    /// Held while the user is being asked for a password: one question at a time.
    pub asking: tokio::sync::Mutex<()>,
    /// When the user last said no to opening it, for the programs that ask (`calm.rs`).
    pub calm: crate::calm::Calm,
}

/// Does `job` on the state on a thread of its own, off the ones that answer the bus: the
/// derivation of a key takes a quarter of a second or more. (The bus answers on its own
/// executor, not on a Tokio runtime, so `spawn_blocking` is not there to be had.)
pub async fn blocking<T: Send + 'static>(
    shared: &Arc<Shared>,
    job: impl FnOnce(&mut State, Instant) -> Result<T, state::Error> + Send + 'static,
) -> Result<T, state::Error> {
    let shared = shared.clone();
    let (done, result) = oneshot::channel();
    std::thread::spawn(move || {
        let _ = done.send(shared.with(job));
    });
    result.await.map_err(|_| state::Error::Interrupted)?
}

impl Shared {
    pub fn new(state: State, idle: Option<Duration>) -> Self {
        Self {
            state: Mutex::new(state),
            idle,
            woke: Notify::new(),
            asking: tokio::sync::Mutex::new(()),
            calm: crate::calm::Calm::default(),
        }
    }

    /// Runs `job` on the state. A thread that panicked with the state in hand leaves it locked
    /// and the service goes on with what it holds: it is only memory.
    pub fn with<T>(&self, job: impl FnOnce(&mut State, Instant) -> T) -> T {
        let mut state = self.state.lock().unwrap_or_else(|poisoned| {
            let mut state = poisoned.into_inner();
            state.lock();
            state
        });
        job(&mut state, Instant::now())
    }

    /// Wipes the key; true if there was one to wipe.
    pub fn lock(&self) -> bool {
        self.with(|state, _| {
            let was = state.is_unlocked();
            state.lock();
            was
        })
    }

    /// Locks if it has been idle for the time; true if it did.
    pub fn lock_if_idle(&self) -> bool {
        match self.idle {
            Some(limit) => self.with(|state, now| state.lock_if_idle(now, limit)),
            None => false,
        }
    }

    /// How long until it locks by itself: `None` if it never does or is locked already.
    pub fn due_in(&self) -> Option<Duration> {
        let limit = self.idle?;
        self.with(|state, now| state.due_in(now, limit))
    }
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared(idle: Option<Duration>) -> (Shared, std::path::PathBuf) {
        let folder = std::env::temp_dir().join(format!(
            "sysdeck-keyringd-shared-{}-{}",
            std::process::id(),
            idle.map_or(0, |idle| idle.as_secs())
        ));
        let _ = std::fs::remove_dir_all(&folder);
        let params = sysdeck_vault::crypto::Params {
            memory_kib: 8,
            passes: 1,
            lanes: 1,
        };
        let state = State::in_folder(&folder).unwrap().with_params(params);
        (Shared::new(state, idle), folder)
    }

    #[test]
    fn the_time_to_lock_counts_down_from_the_limit_and_is_nothing_when_locked_or_never() {
        let (with_limit, folder) = shared(Some(Duration::from_secs(600)));
        assert_eq!(with_limit.due_in(), None);
        with_limit
            .with(|state, now| state.create(b"correct horse", now))
            .unwrap();
        let left = with_limit.due_in().unwrap();
        assert!(left > Duration::from_secs(590) && left <= Duration::from_secs(600));
        assert!(with_limit.lock());
        assert!(!with_limit.lock());
        assert_eq!(with_limit.due_in(), None);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn without_a_limit_nothing_is_due_and_nothing_locks() {
        let (never, folder) = shared(None);
        never
            .with(|state, now| state.create(b"correct horse", now))
            .unwrap();
        assert_eq!(never.due_in(), None);
        assert!(!never.lock_if_idle());
        assert!(never.with(|state, _| state.is_unlocked()));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn the_time_is_the_one_of_the_clock() {
        // After 2023 and before the year 3000.
        assert!((1_700_000_000..32_000_000_000).contains(&unix_now()));
    }
}
