use std::{collections::VecDeque, fs, path::PathBuf};

use futures_util::future::BoxFuture;
use sysdeck_core::keyring::prompt::Kind;
use sysdeck_vault::crypto::Params;
use zeroize::Zeroizing;

use super::*;
use crate::{peer::Unknown, prompt::Unreachable, state::State};

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
pub(super) const PASSWORD: &str = "correct horse";

/// The programs behind the connections of the test.
struct Known;

impl Peers for Known {
    fn identify(&self, sender: &str) -> BoxFuture<'_, Result<Program, Unknown>> {
        let sender = sender.to_owned();
        Box::pin(async move {
            match sender.as_str() {
                ":1.1" | ":1.2" => Ok(program("/usr/bin/secret-tool", "aa")),
                ":1.3" => Ok(program("/usr/bin/secret-tool", "bb")),
                ":1.4" => Ok(program("/usr/bin/git", "cc")),
                _ => Err(Unknown::Gone),
            }
        })
    }
}

pub(super) fn program(exe: &str, hash: &str) -> Program {
    Program {
        exe: exe.to_owned(),
        hash: hash.to_owned(),
    }
}

/// What the user does: the passwords typed, and the answers to "may this program?", in order.
pub(super) struct User {
    pub(super) passwords: Mutex<VecDeque<Option<&'static str>>>,
    answers: Mutex<VecDeque<Result<Option<Verdict>, ()>>>,
    asked: Mutex<Vec<(String, Action)>>,
}

impl User {
    fn new(answers: Vec<Result<Option<Verdict>, ()>>) -> Arc<Self> {
        Arc::new(Self {
            passwords: Mutex::new([Some(PASSWORD)].into()),
            answers: Mutex::new(answers.into()),
            asked: Mutex::default(),
        })
    }

    pub(super) fn asked(&self) -> Vec<(String, Action)> {
        self.asked.lock().unwrap().clone()
    }
}

impl Prompter for User {
    fn ask(
        &self,
        _: Kind,
        _: Option<u32>,
        _: bool,
    ) -> BoxFuture<'_, Result<Option<Zeroizing<String>>, Unreachable>> {
        Box::pin(async move {
            match self.passwords.lock().unwrap().pop_front() {
                Some(typed) => Ok(typed.map(|text| Zeroizing::new(text.to_owned()))),
                None => Err(Unreachable),
            }
        })
    }

    fn allow(
        &self,
        program: &str,
        action: Action,
    ) -> BoxFuture<'_, Result<Option<Verdict>, Unreachable>> {
        let program = program.to_owned();
        Box::pin(async move {
            self.asked.lock().unwrap().push((program, action));
            match self.answers.lock().unwrap().pop_front() {
                Some(Ok(answer)) => Ok(answer),
                _ => Err(Unreachable),
            }
        })
    }
}

pub(super) struct Rig {
    pub(super) access: Access,
    pub(super) shared: Arc<Shared>,
    pub(super) user: Arc<User>,
    folder: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// A keyring that exists and is `open` or locked, and a user who gives these answers.
pub(super) fn rig(label: &str, open: bool, answers: Vec<Result<Option<Verdict>, ()>>) -> Rig {
    let folder =
        std::env::temp_dir().join(format!("sysdeck-access-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    let state = State::in_folder(&folder).unwrap().with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, None));
    shared
        .with(|state, now| state.create(PASSWORD.as_bytes(), now))
        .unwrap();
    if !open {
        shared.lock();
    }
    let user = User::new(answers);
    Rig {
        access: Access::new(shared.clone(), user.clone(), Arc::new(Known)),
        shared,
        user,
        folder,
    }
}

pub(super) fn said(verdict: Verdict) -> Result<Option<Verdict>, ()> {
    Ok(Some(verdict))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_time_the_user_is_asked_with_the_program_and_what_it_wants() {
    let rig = rig("first", true, vec![said(Verdict::Once)]);
    assert_eq!(rig.access.check(":1.1", Action::Write).await, Ok(()));
    assert_eq!(
        rig.user.asked(),
        [("/usr/bin/secret-tool".to_owned(), Action::Write)]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn this_time_is_for_that_connection_and_is_not_asked_again() {
    let rig = rig(
        "once",
        true,
        vec![said(Verdict::Once), said(Verdict::Never)],
    );
    assert_eq!(rig.access.check(":1.1", Action::Read).await, Ok(()));
    assert_eq!(rig.access.check(":1.1", Action::Read).await, Ok(()));
    assert_eq!(rig.user.asked().len(), 1);
    // Another connection of the same program is another time: it asks, and is told never.
    assert_eq!(
        rig.access.check(":1.2", Action::Read).await,
        Err(Refusal::Denied)
    );
    assert_eq!(rig.user.asked().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn this_time_is_not_kept_in_the_vault() {
    let rig = rig("notkept", true, vec![said(Verdict::Once)]);
    rig.access.check(":1.1", Action::Read).await.unwrap();
    let grants = rig.shared.with(|state, now| state.grants(now)).unwrap();
    assert!(grants.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn always_is_kept_and_holds_for_another_connection_of_the_program() {
    let rig = rig("always", true, vec![said(Verdict::Always)]);
    assert_eq!(rig.access.check(":1.1", Action::Read).await, Ok(()));
    assert_eq!(rig.access.check(":1.2", Action::Read).await, Ok(()));
    assert_eq!(rig.user.asked().len(), 1);
    let grants = rig.shared.with(|state, now| state.grants(now)).unwrap();
    assert_eq!(
        grants.standing(&program("/usr/bin/secret-tool", "aa"), Action::Read),
        Some(Standing::Always)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn never_is_kept_and_nobody_is_asked_again() {
    let rig = rig("never", true, vec![said(Verdict::Never)]);
    assert_eq!(
        rig.access.check(":1.1", Action::Read).await,
        Err(Refusal::Denied)
    );
    assert_eq!(
        rig.access.check(":1.2", Action::Read).await,
        Err(Refusal::Denied)
    );
    assert_eq!(rig.user.asked().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_binary_is_asked_again_and_another_program_is_not_let_in_by_it() {
    let rig = rig(
        "replaced",
        true,
        vec![said(Verdict::Always), said(Verdict::Never)],
    );
    rig.access.check(":1.1", Action::Read).await.unwrap();
    // The same path with another hash.
    assert_eq!(
        rig.access.check(":1.3", Action::Read).await,
        Err(Refusal::Denied)
    );
    assert_eq!(rig.user.asked().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_asked_or_was_closed_is_a_no_that_is_not_kept() {
    for answer in [Err(()), Ok(None)] {
        let rig = rig("closed", true, vec![answer, said(Verdict::Always)]);
        assert_eq!(
            rig.access.check(":1.1", Action::Read).await,
            Err(Refusal::Denied)
        );
        let grants = rig.shared.with(|state, now| state.grants(now)).unwrap();
        assert!(grants.is_empty());
        // The next call asks again, and now the user says yes.
        assert_eq!(rig.access.check(":1.1", Action::Read).await, Ok(()));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_that_cannot_be_told_is_denied_without_a_question() {
    let rig = rig("unknown", true, vec![said(Verdict::Always)]);
    assert_eq!(
        rig.access.check(":1.99", Action::Read).await,
        Err(Refusal::Denied)
    );
    assert!(rig.user.asked().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_locked_keyring_is_opened_by_asking_and_then_the_program_is_asked() {
    let rig = rig("locked", false, vec![said(Verdict::Always)]);
    assert_eq!(rig.access.check(":1.1", Action::Read).await, Ok(()));
    assert!(rig.shared.with(|state, _| state.is_unlocked()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_keyring_that_stays_locked_lets_nobody_in() {
    let rig = rig("stays", false, vec![said(Verdict::Always)]);
    rig.user.passwords.lock().unwrap().clear();
    assert_eq!(
        rig.access.check(":1.1", Action::Read).await,
        Err(Refusal::Locked)
    );
    rig.user.passwords.lock().unwrap().push_back(None);
    assert_eq!(
        rig.access.check(":1.1", Action::Read).await,
        Err(Refusal::Locked)
    );
    assert!(rig.user.asked().is_empty());
}
