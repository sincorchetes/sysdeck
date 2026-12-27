//! Switching the mode of SELinux, on a private bus, with a folder of the test's own.

mod common;

use std::fs;

use common::{ChangesWhileAsking, mode, rig, rig_with};
use sysdeck_authz::{AuthError, testing::assert_told};
use sysdeck_core::{daemon::set_selinux_mode, wire::ACTION_SELINUX_MODE as ACTION};

const POLICY: &str = include_str!("../../../data/polkit/org.sysdeck.policy");

#[tokio::test(flavor = "multi_thread")]
async fn permissive_becomes_enforcing_and_it_is_written_down() {
    let rig = rig("on", "0", Ok(())).await;

    set_selinux_mode(&rig.client, true, false, true)
        .await
        .unwrap();

    assert_eq!(mode(&rig), "1");
    assert!(rig.lines.0.lock().unwrap()[0].contains("set SELinux to enforcing"));
    assert_told(&rig.told, 0, &[("mode", "enforcing")], POLICY, ACTION);
}

#[tokio::test(flavor = "multi_thread")]
async fn enforcing_becomes_permissive() {
    let rig = rig("off", "1", Ok(())).await;

    set_selinux_mode(&rig.client, false, true, true)
        .await
        .unwrap();

    assert_eq!(mode(&rig), "0");
    assert_told(&rig.told, 0, &[("mode", "permissive")], POLICY, ACTION);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_authorization_nothing_is_written() {
    let rig = rig("denied", "1", Err(AuthError::NotAuthorized)).await;

    let refused = set_selinux_mode(&rig.client, false, true, true).await;

    assert!(refused.is_err());
    assert_eq!(mode(&rig), "1");
    assert!(rig.lines.0.lock().unwrap()[0].contains("refused"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mode_that_is_not_the_one_the_user_saw_asks_nothing_and_changes_nothing() {
    let rig = rig("stale", "1", Ok(())).await;

    // The user was looking at permissive and wants enforcing, but it already enforces.
    let refused = set_selinux_mode(&rig.client, true, false, true).await;

    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("changed meanwhile")
    );
    assert_eq!(mode(&rig), "1");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mode_that_changes_while_the_password_is_typed_is_not_overwritten() {
    let rig = rig_with("race", "1", |dir| {
        ChangesWhileAsking(dir.join("enforce"), "0")
    })
    .await;

    let refused = set_selinux_mode(&rig.client, false, true, true).await;

    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("changed meanwhile")
    );
    assert_eq!(mode(&rig), "0", "what changed it is left as it left it");
}

#[tokio::test(flavor = "multi_thread")]
async fn asking_for_the_mode_it_already_has_is_refused() {
    let rig = rig("same", "1", Ok(())).await;

    assert!(
        set_selinux_mode(&rig.client, true, true, true)
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn without_selinux_it_says_so_and_creates_nothing() {
    let rig = rig("none", "1", Ok(())).await;
    fs::remove_file(rig.dir.join("enforce")).unwrap();

    let refused = set_selinux_mode(&rig.client, false, true, true).await;

    assert!(refused.unwrap_err().to_string().contains("not running"));
    assert!(!rig.dir.join("enforce").exists());
}
