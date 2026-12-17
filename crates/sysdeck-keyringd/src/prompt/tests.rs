use std::{collections::VecDeque, fs, path::PathBuf, sync::Mutex, time::Duration};

use sysdeck_vault::crypto::Params;

use super::*;
use crate::state::State;

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
const PASSWORD: &str = "correct horse";

/// What the user does, in order, and what was asked of them.
pub(crate) struct Script {
    answers: Mutex<VecDeque<Result<Option<&'static str>, ()>>>,
    asked: Mutex<Vec<(Kind, Option<u32>)>>,
    /// Whether each question said that the password of the login changed.
    changed: Mutex<Vec<bool>>,
    slow: bool,
}

impl Script {
    pub(crate) fn new(answers: Vec<Result<Option<&'static str>, ()>>) -> Self {
        Self {
            answers: Mutex::new(answers.into()),
            asked: Mutex::default(),
            changed: Mutex::default(),
            slow: false,
        }
    }

    pub(crate) fn typing(passwords: &[&'static str]) -> Self {
        Self::new(passwords.iter().map(|p| Ok(Some(*p))).collect())
    }

    pub(crate) fn asked(&self) -> Vec<(Kind, Option<u32>)> {
        self.asked.lock().unwrap().clone()
    }

    pub(crate) fn changed(&self) -> Vec<bool> {
        self.changed.lock().unwrap().clone()
    }
}

impl Prompter for Script {
    fn ask(
        &self,
        kind: Kind,
        attempts_left: Option<u32>,
        login_changed: bool,
    ) -> BoxFuture<'_, Result<Option<Zeroizing<String>>, Unreachable>> {
        Box::pin(async move {
            self.asked.lock().unwrap().push((kind, attempts_left));
            self.changed.lock().unwrap().push(login_changed);
            if self.slow {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            match self.answers.lock().unwrap().pop_front() {
                Some(Ok(answer)) => Ok(answer.map(|text| Zeroizing::new(text.to_owned()))),
                _ => Err(Unreachable),
            }
        })
    }
}

struct Rig {
    shared: Arc<Shared>,
    folder: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn rig(label: &str, made: bool) -> Rig {
    let folder = std::env::temp_dir().join(format!(
        "sysdeck-keyringd-prompt-{label}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&folder);
    let state = State::in_folder(&folder).unwrap().with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, None));
    if made {
        shared
            .with(|state, now| state.create(PASSWORD.as_bytes(), now))
            .unwrap();
        shared.lock();
    }
    Rig { shared, folder }
}

fn open(rig: &Rig) -> bool {
    rig.shared.with(|state, _| state.is_unlocked())
}

#[tokio::test(flavor = "multi_thread")]
async fn the_right_password_opens_the_vault() {
    let rig = rig("right", true);
    let script = Script::typing(&[PASSWORD]);
    assert_eq!(unlock(&rig.shared, &script).await, Ok(true));
    assert!(open(&rig));
    assert_eq!(script.asked(), [(Kind::Unlock, None)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_vault_it_asks_for_a_new_password_and_makes_one() {
    let rig = rig("create", false);
    let script = Script::typing(&[PASSWORD]);
    assert_eq!(unlock(&rig.shared, &script).await, Ok(true));
    assert_eq!(script.asked(), [(Kind::Create, None)]);
    rig.shared.lock();
    assert!(
        rig.shared
            .with(|state, now| state.unlock(PASSWORD.as_bytes(), now))
            .is_ok()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_is_asked_again_with_the_tries_that_are_left() {
    let rig = rig("wrong", true);
    let script = Script::typing(&["nope", "no again", PASSWORD]);
    assert_eq!(unlock(&rig.shared, &script).await, Ok(true));
    assert_eq!(
        script.asked(),
        [
            (Kind::Unlock, None),
            (Kind::Unlock, Some(4)),
            (Kind::Unlock, Some(3))
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn after_the_most_tries_it_gives_up() {
    let rig = rig("many", true);
    let script = Script::typing(&["1", "2", "3", "4", "5", "6"]);
    assert_eq!(
        unlock(&rig.shared, &script).await,
        Err(Refused::TooManyTries)
    );
    assert_eq!(script.asked().len(), MOST_TRIES as usize);
    assert_eq!(script.asked().last(), Some(&(Kind::Unlock, Some(1))));
    assert!(!open(&rig));
}

#[tokio::test(flavor = "multi_thread")]
async fn closing_the_question_is_cancelling_and_nobody_to_ask_is_said() {
    let rig = rig("cancel", true);
    let script = Script::new(vec![Ok(None)]);
    assert_eq!(unlock(&rig.shared, &script).await, Err(Refused::Cancelled));
    let nobody = Script::new(vec![Err(())]);
    assert_eq!(unlock(&rig.shared, &nobody).await, Err(Refused::NoPrompter));
    assert!(!open(&rig));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_open_vault_is_not_asked_about() {
    let rig = rig("open", true);
    rig.shared
        .with(|state, now| state.unlock(PASSWORD.as_bytes(), now))
        .unwrap();
    let script = Script::typing(&[]);
    assert_eq!(unlock(&rig.shared, &script).await, Ok(false));
    assert!(script.asked().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn two_who_need_it_open_share_one_question() {
    let rig = rig("shared", true);
    let mut script = Script::typing(&[PASSWORD]);
    script.slow = true;
    let (first, second) = tokio::join!(unlock(&rig.shared, &script), unlock(&rig.shared, &script));
    let mut results = [first, second];
    results.sort_by_key(|result| *result.as_ref().unwrap());
    assert_eq!(results, [Ok(false), Ok(true)]);
    assert_eq!(script.asked().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_vault_that_cannot_be_read_is_a_failure_and_not_a_wrong_password() {
    let rig = rig("broken", true);
    let file = rig.folder.join("main.vault");
    fs::write(&file, b"not a vault").unwrap();
    let script = Script::typing(&[PASSWORD, PASSWORD]);
    let result = unlock(&rig.shared, &script).await;
    assert!(matches!(result, Err(Refused::State(_))), "{result:?}");
    assert_eq!(script.asked().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn if_somebody_else_opens_it_while_asking_it_stops_asking_and_says_it_did_nothing() {
    let rig = rig("elsewhere", true);
    // The first answer is wrong; before the second question the vault is opened by somebody.
    struct Other<'a>(&'a Rig, Script);
    impl Prompter for Other<'_> {
        fn ask(
            &self,
            kind: Kind,
            left: Option<u32>,
            changed: bool,
        ) -> BoxFuture<'_, Result<Option<Zeroizing<String>>, Unreachable>> {
            if left.is_some() {
                self.0
                    .shared
                    .with(|state, now| state.unlock(PASSWORD.as_bytes(), now))
                    .unwrap();
            }
            self.1.ask(kind, left, changed)
        }
    }
    let other = Other(&rig, Script::typing(&["nope", "never asked"]));
    assert_eq!(unlock(&rig.shared, &other).await, Ok(false));
    assert_eq!(other.1.asked().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_says_when_the_password_of_the_login_changed_and_the_answer_mends_the_slot() {
    use sysdeck_vault::SlotKind;
    let folder = std::env::temp_dir().join(format!(
        "sysdeck-keyringd-prompt-login-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&folder);
    let state = State::in_folder(&folder).unwrap().with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, None));
    shared
        .with(|state, now| state.create_with(SlotKind::Login, PASSWORD.as_bytes(), now))
        .unwrap();
    shared.lock();
    // The login hands over a new password, which does not open it.
    let new = "the new password of the login";
    assert!(
        shared
            .with(|state, now| state.unlock_with_login(new, now))
            .is_err()
    );
    let script = Script::typing(&[PASSWORD]);
    assert_eq!(unlock(&shared, &script).await, Ok(true));
    assert_eq!(script.changed(), [true]);
    shared.lock();
    assert!(
        shared
            .with(|state, now| state.unlock_with_login(new, now))
            .is_ok()
    );
    let _ = fs::remove_dir_all(&folder);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ordinary_question_does_not_say_it() {
    let rig = rig("plain", true);
    let script = Script::typing(&["nope", PASSWORD]);
    assert_eq!(unlock(&rig.shared, &script).await, Ok(true));
    assert_eq!(script.changed(), [false, false]);
}
