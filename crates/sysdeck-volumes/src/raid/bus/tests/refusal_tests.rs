//! What UDisks2 refuses, and the paths that are never sent.

use super::*;

#[tokio::test]
async fn what_udisks_refuses_is_said_in_its_words() {
    let rig = rig().await;
    let idle = Action::Sync {
        array: ARRAY.into(),
        action: SyncAction::Idle,
    };
    let Err(Trouble::Other(text)) = rig.bus.act(idle).await else {
        panic!("it was refused");
    };
    assert!(text.contains("not authorized by polkit"), "{text}");
}

#[tokio::test]
async fn the_watching_goes_on_until_the_panel_is_gone() {
    let rig = rig().await;
    let (tx, rx) = tokio::sync::mpsc::channel(4);
    let waited =
        tokio::time::timeout(std::time::Duration::from_millis(300), rig.bus.watch(tx)).await;
    assert!(waited.is_err(), "it was still watching");
    drop(rx);
}

#[tokio::test]
async fn the_wrong_kind_of_path_is_named_in_the_refusal() {
    let rig = rig().await;
    let start = Action::Start { array: SDA.into() };
    assert_eq!(
        rig.bus.act(start).await,
        Err(Trouble::other("refused an unexpected array path"))
    );
    let add = Action::AddMember {
        array: ARRAY.into(),
        member: pin("/etc/shadow", "/dev/x"),
    };
    assert!(matches!(rig.bus.act(add).await, Err(Trouble::Other(_))));
    let remove = Action::RemoveMember {
        array: ARRAY.into(),
        block: "/etc/shadow".into(),
    };
    assert!(rig.bus.act(remove).await.is_err());
    assert!(rig.calls.lock().unwrap().is_empty());
}

#[test]
fn a_device_path_that_is_not_one_is_refused_before_anything_is_built() {
    assert_eq!(
        object("/etc/shadow"),
        Err(Trouble::other("refused an unexpected device path"))
    );
    assert!(object(SDA).is_ok());
    assert!(require_block("/org/freedesktop/UDisks2/mdraid/r1").is_err());
    assert!(require_block(SDA).is_ok());
}

#[tokio::test]
async fn an_array_that_is_working_is_read_sooner_and_a_quiet_or_stopped_one_is_not() {
    let rig = rig().await;
    let mut snapshot = rig.bus.read().await.unwrap();
    assert!(!rig.bus.working(&snapshot), "idle");
    snapshot.arrays[0].sync_action = "recover".into();
    assert!(rig.bus.working(&snapshot));
    snapshot.arrays[0].sync_action = String::new();
    assert!(!rig.bus.working(&snapshot), "no action at all");
    snapshot.arrays[0].sync_action = "check".into();
    snapshot.arrays[0].running = false;
    assert!(!rig.bus.working(&snapshot), "stopped");
}
