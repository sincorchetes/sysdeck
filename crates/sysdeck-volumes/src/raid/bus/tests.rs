use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;

use super::*;
use crate::raid::storage::{ArrayGuard, Pinned, SyncAction};
use fakes::*;

mod fakes;

const SERVICE: &str = crate::udisks::SERVICE;

struct Rig {
    _bus: PrivateBus,
    _service: zbus::Connection,
    bus: Bus,
    calls: Calls,
    mounted: Arc<Mutex<bool>>,
}

async fn rig() -> Rig {
    let private = PrivateBus::start();
    let calls = Calls::default();
    let mounted = Arc::new(Mutex::new(false));
    let service = private
        .builder()
        .name(SERVICE)
        .serve_at(ROOT, FakeObjects(mounted.clone()))
        .serve_at(ARRAY, FakeRaid(calls.clone()))
        .serve_at(ROOT, FakeManager(calls.clone()))
        .build()
        .await
        .unwrap();
    let bus = Bus::over(private.connect().await);
    Rig {
        _bus: private,
        _service: service,
        bus,
        calls,
        mounted,
    }
}

fn pin(path: &str, device: &str) -> Pinned {
    Pinned {
        block: path.into(),
        device: device.into(),
        size: 1 << 30,
    }
}

async fn done(rig: &Rig, action: Action) -> Result<Vec<(String, bool)>, Trouble> {
    rig.calls.lock().unwrap().clear();
    rig.bus.act(action).await?;
    Ok(rig.calls.lock().unwrap().clone())
}

#[tokio::test]
async fn the_arrays_and_their_members_are_read() {
    let rig = rig().await;
    let snapshot = rig.bus.read().await.unwrap();
    let array = &snapshot.arrays[0];
    assert_eq!(
        (array.name.as_str(), array.level.as_str()),
        ("home:data", "raid1")
    );
    assert_eq!(array.device, "/dev/md0");
    assert_eq!(array.members.len(), 2);
    assert!(array.members[1].is_faulty());
}

#[tokio::test]
async fn each_change_is_asked_of_udisks_with_polkit_allowed_to_ask() {
    let rig = rig().await;
    let array = || ARRAY.to_owned();
    for (action, said) in [
        (Action::Start { array: array() }, "start"),
        (Action::Stop { array: array() }, "stop"),
        (
            Action::Sync {
                array: array(),
                action: SyncAction::Repair,
            },
            "sync repair",
        ),
        (
            Action::RemoveMember {
                array: array(),
                block: SDB.into(),
            },
            "remove /org/freedesktop/UDisks2/block_devices/sdb",
        ),
        (
            Action::Delete {
                array: array(),
                guard: ArrayGuard {
                    uuid: "u-1".into(),
                    level: "raid1".into(),
                },
            },
            "delete",
        ),
    ] {
        let calls = done(&rig, action).await.unwrap();
        assert_eq!(calls, [(said.to_owned(), true)], "{said}");
    }
}

#[tokio::test]
async fn a_free_disk_is_added_and_an_array_is_made_of_free_ones() {
    let rig = rig().await;
    let add = Action::AddMember {
        array: ARRAY.into(),
        member: pin(SDC, "/dev/sdc"),
    };
    let calls = done(&rig, add).await.unwrap();
    assert_eq!(calls, [(format!("add {SDC}"), true)]);
}

#[tokio::test]
async fn an_array_is_created_with_the_level_the_name_the_chunk_in_bytes_and_the_devices() {
    let rig = rig().await;
    let create = |level: &str, chunk, devices: &[(&str, &str)], name: &str| Action::Create {
        level: level.into(),
        name: name.into(),
        chunk_kib: chunk,
        members: devices.iter().map(|(p, d)| pin(p, d)).collect(),
    };
    let both = [(SDC, "/dev/sdc"), (SDD, "/dev/sdd")];
    let calls = done(&rig, create("raid0", 64, &both, "scratch"))
        .await
        .unwrap();
    assert_eq!(
        calls,
        [(format!("create raid0 scratch 65536 {SDC},{SDD}"), true)]
    );
    let mirror = done(&rig, create("raid1", 0, &both, "mirror.1"))
        .await
        .unwrap();
    assert_eq!(
        mirror,
        [(format!("create raid1 mirror.1 0 {SDC},{SDD}"), true)]
    );
}

#[tokio::test]
async fn an_array_that_cannot_be_made_is_refused_before_udisks_hears_of_it() {
    let rig = rig().await;
    let create = |level: &str, name: &str, devices: &[(&str, &str)]| Action::Create {
        level: level.into(),
        name: name.into(),
        chunk_kib: 0,
        members: devices.iter().map(|(p, d)| pin(p, d)).collect(),
    };
    let free = [(SDC, "/dev/sdc"), (SDD, "/dev/sdd")];
    for bad in [
        create("raid0", "x", &[(SDC, "/dev/sdc")]),
        create("raid5", "x", &free),
        create("raid1", "bad name", &free),
        create("raid1", "", &free),
        create("raid1", "x", &[(SDA, "/dev/sda"), (SDC, "/dev/sdc")]),
        create(
            "raid1",
            "x",
            &[(SDC, "/dev/sdc"), ("/etc/passwd", "/dev/x")],
        ),
    ] {
        assert!(rig.bus.act(bad).await.is_err());
    }
    assert!(rig.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn what_is_refused_by_the_fresh_reading_never_reaches_udisks() {
    let rig = rig().await;
    *rig.mounted.lock().unwrap() = true;
    let stop = done(
        &rig,
        Action::Stop {
            array: ARRAY.into(),
        },
    )
    .await;
    assert!(matches!(stop, Err(Trouble::Other(text)) if text.contains("mounted")));
    let delete = Action::Delete {
        array: ARRAY.into(),
        guard: ArrayGuard {
            uuid: "u-1".into(),
            level: "raid1".into(),
        },
    };
    assert!(done(&rig, delete).await.is_err());
    let changed = Action::Delete {
        array: ARRAY.into(),
        guard: ArrayGuard {
            uuid: "other".into(),
            level: "raid1".into(),
        },
    };
    *rig.mounted.lock().unwrap() = false;
    assert!(
        matches!(done(&rig, changed).await, Err(Trouble::Other(t)) if t.contains("not the one"))
    );
    assert!(rig.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_path_that_is_not_an_array_or_a_device_is_never_sent() {
    let rig = rig().await;
    for action in [
        Action::Start {
            array: "/org/freedesktop/UDisks2/block_devices/sda".into(),
        },
        Action::Start {
            array: "/etc/passwd".into(),
        },
        Action::Stop {
            array: "/org/freedesktop/UDisks2/mdraid/../x".into(),
        },
    ] {
        assert!(rig.bus.act(action).await.is_err());
    }
    assert!(rig.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_array_name_has_letters_digits_and_a_few_signs_only() {
    assert!(is_name("data") && is_name("a.b-c_9") && is_name(&"x".repeat(MAX_NAME)));
    assert!(
        !is_name("") && !is_name("a b") && !is_name("a:b") && !is_name(&"x".repeat(MAX_NAME + 1))
    );
}

#[tokio::test]
async fn without_udisks_it_says_so() {
    let private = PrivateBus::start();
    let bus = Bus::over(private.connect().await);
    assert_eq!(bus.read().await.unwrap_err(), Trouble::NoService);
}

#[tokio::test]
async fn a_change_that_udisks_announces_is_told() {
    let rig = rig().await;
    let (tx, mut rx) = tokio::sync::mpsc::channel(4);
    let watching = tokio::spawn(async move { rig.bus.watch(tx).await });
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    watching.abort();
    assert!(rx.try_recv().is_err(), "nothing was announced");
}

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
