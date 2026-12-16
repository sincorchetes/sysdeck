use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;

use super::*;
use crate::{
    btrfs::storage::{FsGuard, SubvolumePin},
    candidates::Pinned,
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
    mount: Arc<Mutex<String>>,
}

async fn rig() -> Rig {
    let private = PrivateBus::start();
    let calls = Calls::default();
    let mount = Arc::new(Mutex::new("/mnt/data".to_owned()));
    let service = private
        .builder()
        .name(SERVICE)
        .serve_at(ROOT, FakeObjects(mount.clone()))
        .serve_at(MANAGER, FakeManager(calls.clone()))
        .serve_at(SDA1, FakeFs(calls.clone()))
        .serve_at(SDB1, FakeFs(calls.clone()))
        .build()
        .await
        .unwrap();
    let bus = Bus::over(private.connect().await);
    Rig {
        _bus: private,
        _service: service,
        bus,
        calls,
        mount,
    }
}

fn pin(path: &str, device: &str) -> Pinned {
    Pinned {
        block: path.into(),
        device: device.into(),
        size: 1 << 30,
    }
}

fn guard() -> FsGuard {
    FsGuard { uuid: "u-1".into() }
}

async fn done(rig: &Rig, action: Action) -> Result<Vec<(String, bool)>, Trouble> {
    rig.calls.lock().unwrap().clear();
    rig.bus.act(action).await?;
    Ok(rig.calls.lock().unwrap().clone())
}

#[tokio::test]
async fn the_filesystems_their_devices_and_their_subvolumes_are_read() {
    let rig = rig().await;
    let snapshot = rig.bus.read().await.unwrap();
    let [fs] = &snapshot.filesystems[..] else {
        panic!("one filesystem");
    };
    assert_eq!(
        (fs.label.as_str(), fs.members.len(), fs.mounts.clone()),
        ("data", 2, vec!["/mnt/data".to_owned()])
    );
    let paths: Vec<_> = fs.subvolumes.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(paths, ["home", "snap"]);
    assert!(!rig.bus.working(&snapshot));
}

#[tokio::test]
async fn each_change_is_asked_of_udisks_with_polkit_allowed_to_ask() {
    let rig = rig().await;
    let fs = || SDA1.to_owned();
    let cases = [
        (
            Action::AddDevice {
                fs: fs(),
                guard: guard(),
                member: pin(SDC, "/dev/sdc"),
            },
            format!("add {SDC}"),
        ),
        (
            Action::RemoveDevice {
                fs: fs(),
                guard: guard(),
                block: SDB1.into(),
            },
            format!("remove {SDB1}"),
        ),
        (
            Action::CreateSubvolume {
                fs: fs(),
                guard: guard(),
                name: "data".into(),
            },
            "subvolume data".to_owned(),
        ),
        (
            Action::Snapshot {
                fs: fs(),
                guard: guard(),
                source: SubvolumePin {
                    id: 256,
                    path: "home".into(),
                },
                dest: "home-old".into(),
                read_only: true,
            },
            "snapshot home home-old ro=true".to_owned(),
        ),
        (
            Action::RemoveSubvolume {
                fs: fs(),
                guard: guard(),
                subvolume: SubvolumePin {
                    id: 257,
                    path: "snap".into(),
                },
            },
            "remove subvolume snap".to_owned(),
        ),
    ];
    for (action, said) in cases {
        let calls = done(&rig, action).await.unwrap();
        assert_eq!(calls, [(said.clone(), true)], "{said}");
    }
}

#[tokio::test]
async fn a_filesystem_is_made_of_free_devices_with_its_levels() {
    let rig = rig().await;
    let make = Action::CreateFilesystem {
        label: "fresh".into(),
        data: "raid1".into(),
        metadata: "raid1".into(),
        members: vec![pin(SDC, "/dev/sdc"), pin(SDD, "/dev/sdd")],
    };
    let calls = done(&rig, make).await.unwrap();
    assert_eq!(
        calls,
        [(format!("create fresh raid1 raid1 {SDC},{SDD}"), true)]
    );
}

#[tokio::test]
async fn what_the_fresh_reading_refuses_never_reaches_udisks() {
    let rig = rig().await;
    let make = |name: &str| Action::CreateSubvolume {
        fs: SDA1.into(),
        guard: guard(),
        name: name.into(),
    };
    for bad in ["../x", "home", "/abs", ""] {
        assert!(done(&rig, make(bad)).await.is_err(), "{bad:?}");
    }
    let changed = Action::SetLabel {
        fs: SDA1.into(),
        guard: FsGuard {
            uuid: "other".into(),
        },
        label: "x".into(),
    };
    assert!(
        matches!(done(&rig, changed).await, Err(Trouble::Other(t)) if t.contains("not the one"))
    );
    *rig.mount.lock().unwrap() = "/".to_owned();
    let remove = Action::RemoveSubvolume {
        fs: SDA1.into(),
        guard: guard(),
        subvolume: SubvolumePin {
            id: 257,
            path: "snap".into(),
        },
    };
    assert!(
        matches!(done(&rig, remove).await, Err(Trouble::Other(t)) if t.contains("system stands"))
    );
    assert!(rig.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_path_that_is_not_a_block_device_is_never_sent() {
    let rig = rig().await;
    for action in [
        Action::SetLabel {
            fs: "/etc/passwd".into(),
            guard: guard(),
            label: "x".into(),
        },
        Action::AddDevice {
            fs: "/etc/passwd".into(),
            guard: guard(),
            member: pin(SDC, "/dev/sdc"),
        },
    ] {
        assert!(rig.bus.act(action).await.is_err());
    }
    assert!(rig.calls.lock().unwrap().is_empty());
    assert!(require_fs("/etc/shadow").is_err() && require_fs(SDA1).is_ok());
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
async fn a_label_is_sent_only_while_the_filesystem_is_not_mounted() {
    let rig = rig().await;
    let set = || Action::SetLabel {
        fs: SDA1.into(),
        guard: guard(),
        label: "new".into(),
    };
    let said = done(&rig, set()).await.unwrap_err();
    assert!(matches!(said, Trouble::Other(text) if text.contains("unmount")));
    assert!(rig.calls.lock().unwrap().is_empty());
    *rig.mount.lock().unwrap() = String::new();
    assert_eq!(
        done(&rig, set()).await.unwrap(),
        [("label new".to_owned(), true)]
    );
}
