use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;

use super::*;
use crate::{
    candidates::Pinned,
    lvm::storage::{GroupGuard, VolumeGuard},
    props::ROOT,
    udisks::SERVICE,
};
use fakes::*;

mod fakes;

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
        .serve_at(MANAGER, FakeManager(calls.clone()))
        .serve_at(GROUP, FakeGroup(calls.clone()))
        .serve_at(ROOT_LV, FakeVolume(calls.clone()))
        .serve_at(HOME_LV, FakeVolume(calls.clone()))
        .serve_at(FACE, FakeFilesystem(calls.clone()))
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

fn volume_guard(name: &str) -> VolumeGuard {
    VolumeGuard {
        uuid: format!("lv-{name}"),
    }
}

#[tokio::test]
async fn the_groups_their_devices_and_their_volumes_are_read() {
    let rig = rig().await;
    let snapshot = rig.bus.read().await.unwrap();
    let group = &snapshot.groups[0];
    assert_eq!(
        (
            group.name.as_str(),
            group.devices.len(),
            group.volumes.len()
        ),
        ("data", 2, 2)
    );
    assert_eq!(group.volumes[0].name, "home");
    assert_eq!(group.volumes[1].device, "/dev/dm-0");
    assert!(!rig.bus.working(&snapshot));
}

#[tokio::test]
async fn each_change_is_asked_of_udisks_with_polkit_allowed_to_ask() {
    let rig = rig().await;
    let group = || GROUP.to_owned();
    let cases = [
        (
            Action::DeleteGroup {
                group: group(),
                guard: GroupGuard {
                    uuid: "vg-1".into(),
                },
            },
            "delete group wipe=true",
        ),
        (
            Action::AddDevice {
                group: group(),
                member: pin(SDC, "/dev/sdc"),
            },
            "add /org/freedesktop/UDisks2/block_devices/sdc",
        ),
        (
            Action::RemoveDevice {
                group: group(),
                block: SDB1.into(),
            },
            "remove /org/freedesktop/UDisks2/block_devices/sdb1 wipe=true",
        ),
        (
            Action::CreateVolume {
                group: group(),
                name: "data".into(),
                size: 1 << 20,
            },
            "volume data 1048576",
        ),
        (
            Action::Activate {
                volume: HOME_LV.into(),
            },
            "activate",
        ),
        (
            Action::Snapshot {
                volume: ROOT_LV.into(),
                name: "before".into(),
                size: 1 << 20,
            },
            "snapshot before 1048576",
        ),
        (
            Action::Deactivate {
                volume: ROOT_LV.into(),
            },
            "deactivate",
        ),
        (
            Action::DeleteVolume {
                volume: ROOT_LV.into(),
                guard: volume_guard("root"),
            },
            "delete volume",
        ),
    ];
    for (action, said) in cases {
        let calls = done(&rig, action).await.unwrap();
        assert_eq!(calls, [(said.to_owned(), true)], "{said}");
    }
}

#[tokio::test]
async fn a_device_with_data_is_emptied_before_it_is_taken_out() {
    let rig = rig().await;
    // sda1 is full and sdb1 has all its room free: what it keeps fits there.
    let empty = Action::EmptyDevice {
        group: GROUP.into(),
        block: SDA1.into(),
    };
    assert_eq!(
        done(&rig, empty).await.unwrap(),
        [(format!("empty {SDA1}"), true)]
    );
    let out = Action::RemoveDevice {
        group: GROUP.into(),
        block: SDA1.into(),
    };
    assert!(matches!(done(&rig, out).await, Err(Trouble::Other(t)) if t.contains("move it off")));
    let nothing = Action::EmptyDevice {
        group: GROUP.into(),
        block: SDB1.into(),
    };
    assert!(
        matches!(done(&rig, nothing).await, Err(Trouble::Other(t)) if t.contains("nothing to move"))
    );
}

#[tokio::test]
async fn a_group_is_made_of_free_devices() {
    let rig = rig().await;
    let make = Action::CreateGroup {
        name: "fresh".into(),
        members: vec![pin(SDC, "/dev/sdc"), pin(SDD, "/dev/sdd")],
    };
    let calls = done(&rig, make).await.unwrap();
    assert_eq!(calls, [(format!("group fresh {SDC},{SDD}"), true)]);
}

#[tokio::test]
async fn a_volume_is_made_bigger_and_then_its_filesystem() {
    let rig = rig().await;
    let grow = |filesystem: Option<&str>| Action::GrowVolume {
        volume: ROOT_LV.into(),
        new_size: 3 << 29,
        filesystem: filesystem.map(str::to_owned),
        guard: volume_guard("root"),
    };
    let bare = done(&rig, grow(None)).await.unwrap();
    assert_eq!(bare, [("resize 1610612736 pvs=0".to_owned(), true)]);
    let with = done(&rig, grow(Some(FACE))).await.unwrap();
    assert_eq!(
        with,
        [
            ("resize 1610612736 pvs=0".to_owned(), true),
            ("filesystem resize 0".to_owned(), true)
        ]
    );
}

#[tokio::test]
async fn what_the_fresh_reading_refuses_never_reaches_udisks() {
    let rig = rig().await;
    *rig.mounted.lock().unwrap() = true;
    let deactivate = done(
        &rig,
        Action::Deactivate {
            volume: ROOT_LV.into(),
        },
    )
    .await;
    assert!(matches!(deactivate, Err(Trouble::Other(t)) if t.contains("mounted")));
    let delete = Action::DeleteGroup {
        group: GROUP.into(),
        guard: GroupGuard {
            uuid: "vg-1".into(),
        },
    };
    assert!(done(&rig, delete).await.is_err());
    *rig.mounted.lock().unwrap() = false;
    let changed = Action::DeleteVolume {
        volume: ROOT_LV.into(),
        guard: volume_guard("other"),
    };
    assert!(
        matches!(done(&rig, changed).await, Err(Trouble::Other(t)) if t.contains("not the one"))
    );
    let smaller = Action::GrowVolume {
        volume: ROOT_LV.into(),
        new_size: 1,
        filesystem: None,
        guard: volume_guard("root"),
    };
    assert!(done(&rig, smaller).await.is_err());
    assert!(rig.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_path_that_is_not_a_group_a_volume_or_a_device_is_never_sent() {
    let rig = rig().await;
    for action in [
        Action::DeleteGroup {
            group: SDA1.into(),
            guard: GroupGuard { uuid: "x".into() },
        },
        Action::Activate {
            volume: GROUP.into(),
        },
        Action::Deactivate {
            volume: "/etc/passwd".into(),
        },
        Action::AddDevice {
            group: "/org/freedesktop/UDisks2/lvm2/../x".into(),
            member: pin(SDC, "/dev/sdc"),
        },
    ] {
        assert!(rig.bus.act(action).await.is_err());
    }
    assert!(rig.calls.lock().unwrap().is_empty());
    assert!(require_group(ROOT_LV).is_err() && require_group(GROUP).is_ok());
    assert!(require_volume(GROUP).is_err() && require_volume(ROOT_LV).is_ok());
    assert_eq!(
        object("/etc/shadow"),
        Err(Trouble::other("refused an unexpected device path"))
    );
    assert!(object(SDC).is_ok());
}

#[tokio::test]
async fn without_udisks_it_says_so() {
    let private = PrivateBus::start();
    let bus = Bus::over(private.connect().await);
    assert_eq!(bus.read().await.unwrap_err(), Trouble::NoService);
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
async fn a_filesystem_path_that_is_not_a_device_is_refused_before_the_volume_is_touched() {
    let rig = rig().await;
    let grow = Action::GrowVolume {
        volume: ROOT_LV.into(),
        new_size: 3 << 29,
        filesystem: Some("/etc/shadow".into()),
        guard: volume_guard("root"),
    };
    assert!(rig.bus.run(grow).await.is_err());
    assert!(rig.calls.lock().unwrap().is_empty());
}
