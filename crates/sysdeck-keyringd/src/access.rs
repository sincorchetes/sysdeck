//! May this program have the secrets? The question of the Secret Service, answered before any
//! secret is read or written: who it is (`peer`), what the user said before (`grants`), and, the
//! first time, the user is asked in the modal window. Every answer, *this time* included, is for
//! the action it was asked about: reading or writing (and deleting, which is writing). A program
//! that was let read is asked again before it writes (finding A-04 of the audit of 2026-12-29).

use std::{collections::HashSet, sync::Arc, sync::Mutex};

use sysdeck_core::keyring::prompt::{Action, Verdict};

use crate::{
    grants::Standing,
    peer::{Peers, Program},
    prompt::Prompter,
    shared::{Shared, unix_now},
};

/// Most connections whose *this time* is remembered; past it the oldest answers are forgotten
/// and asked again, which only costs the user a question.
const MOST_ONCE: usize = 1024;

/// Why a program may not have the secrets.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The user said never, or closed the question, or there was nobody to ask, or the program
    /// could not be told.
    Denied,
    /// The keyring is locked and was not opened.
    Locked,
}

pub struct Access {
    shared: Arc<Shared>,
    prompter: Arc<dyn Prompter>,
    peers: Arc<dyn Peers>,
    /// *This time*: a connection (its unique name, which the bus never reuses), the program it
    /// was and the action it was let do. Gone when the keyring locks.
    once: Mutex<Once>,
    /// The turns of `peek`: telling a program apart costs a thread and a hash, and a property
    /// can be read by anyone, so only a few are told apart at once (`peek.rs`).
    peeking: tokio::sync::Semaphore,
}

/// The programs let through this time, and how many times the keyring had locked when they were.
#[derive(Default)]
struct Once {
    locks: u64,
    programs: HashSet<(String, Program, Action)>,
}

impl Access {
    pub fn new(shared: Arc<Shared>, prompter: Arc<dyn Prompter>, peers: Arc<dyn Peers>) -> Self {
        Self {
            shared,
            prompter,
            peers,
            once: Mutex::default(),
            peeking: tokio::sync::Semaphore::new(peek::MOST_AT_ONCE),
        }
    }

    /// Which program `sender` runs, if it can be told: what a session is counted by.
    pub async fn program_of(&self, sender: &str) -> Option<Program> {
        self.peers.identify(sender).await.ok()
    }

    /// Lets the program of `sender` through, or says why not. If the keyring is locked the user
    /// is asked to open it first (the grants are in the vault).
    pub async fn check(&self, sender: &str, action: Action) -> Result<(), Refusal> {
        let program = self.peers.identify(sender).await.map_err(|why| {
            eprintln!("sysdeck-keyringd: {sender} is denied: it cannot be told ({why:?})");
            Refusal::Denied
        })?;
        self.open().await?;
        if self.allowed_this_time(sender, &program, action) {
            return Ok(());
        }
        match self.standing(&program, action) {
            Some(Standing::Always) => Ok(()),
            Some(Standing::Never) => Err(Refusal::Denied),
            None => self.ask(sender, program, action).await,
        }
    }

    /// Opens the keyring if it is locked, by asking the user.
    async fn open(&self) -> Result<(), Refusal> {
        if self.shared.with(|state, _| state.is_unlocked()) {
            return Ok(());
        }
        crate::calm::unlock_for_a_program(&self.shared, self.prompter.as_ref())
            .await
            .map(|_| ())
            .map_err(|_| Refusal::Locked)
    }

    /// *This time*, forgotten whenever the keyring has locked since it was said.
    fn once(&self) -> std::sync::MutexGuard<'_, Once> {
        let locks = self.shared.with(|state, _| state.locks());
        let mut once = self.once.lock().unwrap_or_else(|p| p.into_inner());
        if once.locks != locks {
            once.programs.clear();
            once.locks = locks;
        }
        once
    }

    fn allowed_this_time(&self, sender: &str, program: &Program, action: Action) -> bool {
        self.once()
            .programs
            .contains(&(sender.to_owned(), program.clone(), action))
    }

    fn standing(&self, program: &Program, action: Action) -> Option<Standing> {
        self.shared
            .with(|state, now| state.grants(now))
            .ok()
            .and_then(|grants| grants.standing(program, action))
    }

    /// The first time. One question at a time, and the answer of whoever was before is looked at
    /// again, so that two calls of one program ask once.
    async fn ask(&self, sender: &str, program: Program, action: Action) -> Result<(), Refusal> {
        let _asking = self.shared.asking.lock().await;
        if self.allowed_this_time(sender, &program, action) {
            return Ok(());
        }
        if let Some(standing) = self.standing(&program, action) {
            return judge(standing);
        }
        let verdict = self
            .prompter
            .allow(&program.exe, action)
            .await
            .map_err(|_| {
                eprintln!(
                    "sysdeck-keyringd: {} is denied: nobody could be asked",
                    program.exe
                );
                Refusal::Denied
            })?
            .ok_or(Refusal::Denied)?;
        eprintln!(
            "sysdeck-keyringd: {} is told {}",
            program.exe,
            verdict.word()
        );
        match verdict {
            Verdict::Once => {
                self.remember_this_time(sender, program, action);
                Ok(())
            }
            Verdict::Always => self.keep(program, action, Standing::Always),
            Verdict::Never => self.keep(program, action, Standing::Never),
        }
    }

    fn remember_this_time(&self, sender: &str, program: Program, action: Action) {
        let mut once = self.once();
        if once.programs.len() >= MOST_ONCE {
            once.programs.clear();
        }
        once.programs.insert((sender.to_owned(), program, action));
    }

    /// Writes what the user said in the vault. If it cannot be written the answer is still
    /// obeyed for this call (yes is yes, no is no), and the user is asked again next time.
    fn keep(&self, program: Program, action: Action, standing: Standing) -> Result<(), Refusal> {
        let kept = self.shared.with(|state, now| -> Result<usize, ()> {
            let mut grants = state.grants(now).map_err(|_| ())?;
            let forgotten = grants.set(program, action, standing).map_err(|_| ())?;
            state.set_grants(&grants, unix_now(), now).map_err(|_| ())?;
            Ok(forgotten)
        });
        match kept {
            Err(()) => {
                eprintln!("sysdeck-keyringd: what the user said of a program could not be kept");
            }
            Ok(0) => {}
            Ok(forgotten) => eprintln!(
                "sysdeck-keyringd: what was said of {forgotten} earlier version(s) of that \
                 program was forgotten"
            ),
        }
        judge(standing)
    }
}

fn judge(standing: Standing) -> Result<(), Refusal> {
    match standing {
        Standing::Always => Ok(()),
        Standing::Never => Err(Refusal::Denied),
    }
}

mod peek;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod crowd_tests;

#[cfg(test)]
mod peek_tests;

#[cfg(test)]
mod action_tests;
