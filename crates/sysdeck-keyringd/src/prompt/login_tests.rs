//! When the password of the login changed: the previous one opens the vault, and the `login` slot
//! takes the new one only if the user types it again (finding A-03 of the audit of 2026-12-29).

use std::{fs, path::PathBuf};

use sysdeck_vault::{SlotKind, crypto::Params};

use super::{tests::Script, *};
use crate::state::State;

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
const OLD: &str = "the previous password of the login";
const NEW: &str = "the new password of the login";

/// A vault made with the login password, locked, and then given a login password that does not
/// open it, the way `sysdeck-keyring-login` gives it.
struct Rig {
    shared: Arc<Shared>,
    folder: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn given(label: &str, given: &str) -> Rig {
    let folder = std::env::temp_dir().join(format!(
        "sysdeck-keyringd-prompt-login-{label}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&folder);
    let state = State::in_folder(&folder).unwrap().with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, None));
    shared
        .with(|state, now| state.create_with(SlotKind::Login, OLD.as_bytes(), now))
        .unwrap();
    shared.lock();
    assert!(
        shared
            .with(|state, now| state.unlock_with_login(given, now))
            .is_err()
    );
    Rig { shared, folder }
}

impl Rig {
    /// Whether the login, giving `password`, opens the vault now.
    fn login_opens_with(&self, password: &str) -> bool {
        self.shared.lock();
        self.shared
            .with(|state, now| state.unlock_with_login(password, now))
            .is_ok()
    }

    fn still_remembered(&self) -> bool {
        self.shared.with(|state, now| state.login_changed(now))
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_new_password_typed_again_mends_the_slot() {
    let rig = given("mends", NEW);
    let script = Script::typing(&[OLD, NEW]);
    assert_eq!(unlock(&rig.shared, &script).await, Ok(true));
    assert_eq!(script.asked(), [(Kind::Unlock, None), (Kind::Login, None)]);
    assert_eq!(script.changed(), [true]);
    assert!(!rig.still_remembered());
    assert!(rig.login_opens_with(NEW));
    assert!(!rig.login_opens_with(OLD));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_that_a_program_planted_is_not_written_when_the_user_types_their_own() {
    let rig = given("planted", "planted by a program");
    let script = Script::typing(&[OLD, NEW]);
    assert_eq!(unlock(&rig.shared, &script).await, Ok(true));
    assert!(!rig.still_remembered(), "it is forgotten");
    assert!(!rig.login_opens_with("planted by a program"));
    assert!(rig.login_opens_with(OLD), "the slot is as it was");
}

#[tokio::test(flavor = "multi_thread")]
async fn closing_the_second_box_or_nobody_to_ask_leaves_the_slot_and_the_vault_open() {
    for (label, second) in [("closed", Ok(None)), ("nobody", Err(()))] {
        let rig = given(label, NEW);
        let script = Script::new(vec![Ok(Some(OLD)), second]);
        assert_eq!(unlock(&rig.shared, &script).await, Ok(true), "{label}");
        assert!(rig.shared.with(|state, _| state.is_unlocked()), "{label}");
        assert!(!rig.still_remembered(), "{label}");
        assert!(!rig.login_opens_with(NEW), "{label}");
        assert!(rig.login_opens_with(OLD), "{label}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn with_nothing_remembered_the_new_password_is_not_asked() {
    let rig = given("plain", NEW);
    rig.shared.lock();
    let script = Script::typing(&[OLD]);
    assert_eq!(unlock(&rig.shared, &script).await, Ok(true));
    assert_eq!(script.asked(), [(Kind::Unlock, None)]);
}
