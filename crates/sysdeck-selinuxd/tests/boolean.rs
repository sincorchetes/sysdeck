//! Switching the booleans of the policy, on a private bus, with a folder of the test's own.

mod common;

use std::fs;

use common::{ChangesWhileAsking, Rig, rig, rig_with};
use sysdeck_authz::{AuthError, testing::assert_told};
use sysdeck_core::{daemon::set_selinux_boolean, wire::ACTION_SELINUX_BOOLEAN};

const BOOLEAN: &str = "httpd_can_network_connect";

fn boolean(rig: &Rig, name: &str) -> String {
    fs::read_to_string(rig.dir.join("booleans").join(name)).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_boolean_is_written_committed_and_written_down() {
    let rig = rig("bool", "1", Ok(())).await;

    set_selinux_boolean(&rig.client, BOOLEAN, true, false, true)
        .await
        .unwrap();

    assert!(boolean(&rig, BOOLEAN).starts_with('1'));
    assert_eq!(
        fs::read_to_string(rig.dir.join("commit_pending_bools")).unwrap(),
        "1"
    );
    let lines = rig.lines.0.lock().unwrap();
    assert!(
        lines[0].contains(&format!("set SELinux boolean {BOOLEAN} to on")),
        "{lines:?}"
    );
    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    let on = [("boolean", BOOLEAN), ("state", "on")];
    assert_told(&rig.told, 0, &on, policy, ACTION_SELINUX_BOOLEAN);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_question_about_turning_a_boolean_off_says_off() {
    let rig = rig("bool-off", "1", Ok(())).await;
    fs::write(rig.dir.join("booleans").join(BOOLEAN), "1 1\n").unwrap();

    set_selinux_boolean(&rig.client, BOOLEAN, false, true, true)
        .await
        .unwrap();

    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    let off = [("boolean", BOOLEAN), ("state", "off")];
    assert_told(&rig.told, 0, &off, policy, ACTION_SELINUX_BOOLEAN);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_boolean_without_authorization_is_not_touched() {
    let rig = rig("bool-denied", "1", Err(AuthError::NotAuthorized)).await;

    assert!(
        set_selinux_boolean(&rig.client, BOOLEAN, true, false, true)
            .await
            .is_err()
    );

    assert_eq!(boolean(&rig, BOOLEAN), "0 0\n");
    assert_eq!(
        fs::read_to_string(rig.dir.join("commit_pending_bools")).unwrap(),
        ""
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_boolean_that_is_not_as_the_user_saw_it_is_refused() {
    let rig = rig("bool-stale", "1", Ok(())).await;

    // The user saw it on and wants it off, but it is off already.
    let refused = set_selinux_boolean(&rig.client, BOOLEAN, false, true, true).await;

    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("changed meanwhile")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_boolean_that_changes_while_the_password_is_typed_is_not_overwritten() {
    let rig = rig_with("bool-race", "1", |dir| {
        ChangesWhileAsking(dir.join("booleans").join(BOOLEAN), "1 1\n")
    })
    .await;

    let refused = set_selinux_boolean(&rig.client, BOOLEAN, true, false, true).await;

    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("changed meanwhile")
    );
    assert_eq!(
        fs::read_to_string(rig.dir.join("commit_pending_bools")).unwrap(),
        ""
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_committed_while_another_change_is_waiting() {
    let rig = rig("bool-waiting", "1", Ok(())).await;
    fs::write(rig.dir.join("booleans/other_one"), "0 1\n").unwrap();

    let refused = set_selinux_boolean(&rig.client, BOOLEAN, true, false, true).await;

    assert!(refused.unwrap_err().to_string().contains("waiting"));
    assert_eq!(boolean(&rig, BOOLEAN), "0 0\n");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_the_name_of_a_boolean_is_refused_and_not_repeated_in_the_journal() {
    let rig = rig("bool-names", "1", Ok(())).await;
    fs::write(rig.dir.join("booleans/other_one"), "0 0\n").unwrap();

    for bad in ["../enforce", "a b", "", "no_such_boolean"] {
        assert!(
            set_selinux_boolean(&rig.client, bad, true, false, true)
                .await
                .is_err(),
            "{bad:?}"
        );
    }

    assert_eq!(
        fs::read_to_string(rig.dir.join("enforce")).unwrap().trim(),
        "1"
    );
    let lines = rig.lines.0.lock().unwrap();
    assert!(lines.iter().all(|l| !l.contains("../enforce")), "{lines:?}");
}
