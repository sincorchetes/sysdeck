//! Btrfs: a filesystem of three disks made, grown, shrunk, labelled and filled with subvolumes
//! and snapshots, through the same bus and guards as the tab, on a real UDisks2.

use std::collections::HashMap;

use zbus::{Variant, proxy::MethodFlags};

use super::{Report, offered_pin, settle};
use crate::{
    btrfs::{
        bus::Bus,
        model::{Fs, Snapshot},
        storage::{Action, FsGuard, SubvolumePin},
    },
    storage::Storage,
    udisks::Conn,
};

async fn read(bus: &Bus) -> Result<Snapshot, String> {
    bus.read().await.map_err(|e| format!("{e:?}"))
}

async fn act(bus: &Bus, action: Action) -> Result<(), String> {
    let done = bus.act(action).await.map_err(|e| format!("{e:?}"));
    settle().await;
    done
}

/// The filesystem with this label, as it is now.
pub(super) async fn fs_of(bus: &Bus, label: &str) -> Result<Fs, String> {
    read(bus)
        .await?
        .filesystems
        .into_iter()
        .find(|fs| fs.label == label)
        .ok_or_else(|| format!("no filesystem labelled {label}"))
}

/// Mounts it as the Disks panel does, so that its subvolumes can be read and changed.
pub async fn mount(conn: &Conn, block: &str) -> Result<String, String> {
    let options: HashMap<&str, Variant> = HashMap::new();
    let proxy = filesystem(conn, block).await?;
    let at: Option<String> = proxy
        .call_with_flags("Mount", MethodFlags::ALLOW_INTERACTIVE_AUTH, &(options,))
        .await
        .map_err(|e| e.to_string())?;
    Ok(at.unwrap_or_default())
}

pub async fn unmount(conn: &Conn, block: &str) -> Result<(), String> {
    let options: HashMap<&str, Variant> = HashMap::new();
    let proxy = filesystem(conn, block).await?;
    proxy
        .call_with_flags::<_, _, ()>("Unmount", MethodFlags::ALLOW_INTERACTIVE_AUTH, &(options,))
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

async fn filesystem<'a>(conn: &'a Conn, block: &'a str) -> Result<zbus::Proxy<'a>, String> {
    conn.proxy(block, "org.freedesktop.UDisks2.Filesystem")
        .await
        .map_err(|e| format!("{e:?}"))
}

/// A filesystem of the first three devices, labelled `label`, with data and metadata in `level`.
pub async fn make(
    r: &mut Report,
    bus: &Bus,
    conn: &Conn,
    label: &str,
    level: &str,
    devices: &[String],
) -> Option<Fs> {
    let mut members = Vec::new();
    for device in devices {
        members.push(r.step(
            &format!("{device} is offered as a free disk"),
            offered_pin(conn, device).await,
        )?);
    }
    let action = Action::CreateFilesystem {
        label: label.into(),
        data: level.into(),
        metadata: level.into(),
        members,
    };
    r.step(
        &format!("make the {level} filesystem {label}"),
        act(bus, action).await,
    )?;
    let fs = r.step("the new filesystem is listed", fs_of(bus, label).await)?;
    r.check(
        "it has all its devices",
        fs.members.len() == devices.len(),
        fs.members.len(),
    );
    Some(fs)
}

pub async fn run(r: &mut Report, devices: &[String]) {
    let [first, second, third] = devices else {
        r.check("three devices were given", false, devices.len());
        return;
    };
    let (bus, conn) = (Bus::default(), Conn::default());
    let Some(fs) = make(
        r,
        &bus,
        &conn,
        "chk",
        "raid1",
        &[first.clone(), second.clone()],
    )
    .await
    else {
        return;
    };
    let guard = FsGuard {
        uuid: fs.uuid.clone(),
    };
    let at = r.step(
        "mount it, as the Disks panel does",
        mount(&conn, &fs.block).await,
    );
    println!("mounted at {at:?}");
    settle().await;
    let Some(fs) = r.step("it is listed as mounted", fs_of(&bus, "chk").await) else {
        return;
    };
    r.check(
        "it says where it is mounted",
        fs.is_mounted(),
        format!("{:?}", fs.mounts),
    );

    let make_data = Action::CreateSubvolume {
        fs: fs.block.clone(),
        guard: guard.clone(),
        name: "data".into(),
    };
    r.step("make the subvolume data", act(&bus, make_data).await);
    let fs = fs_of(&bus, "chk").await.unwrap_or(fs);
    let data = fs.subvolumes.iter().find(|s| s.path == "data").cloned();
    r.check(
        "the subvolume is listed",
        data.is_some(),
        format!("{:?}", fs.subvolumes),
    );
    let Some(data) = data else { return };

    let source = SubvolumePin {
        id: data.id,
        path: data.path.clone(),
    };
    let snapshot = Action::Snapshot {
        fs: fs.block.clone(),
        guard: guard.clone(),
        source,
        dest: "data-snap".into(),
        read_only: true,
    };
    r.step("make a read-only snapshot of it", act(&bus, snapshot).await);
    let fs = fs_of(&bus, "chk").await.unwrap_or(fs);
    let snap = fs
        .subvolumes
        .iter()
        .find(|s| s.path == "data-snap")
        .cloned();
    r.check(
        "the snapshot is listed",
        snap.is_some(),
        format!("{:?}", fs.subvolumes),
    );

    let relabel = Action::SetLabel {
        fs: fs.block.clone(),
        guard: guard.clone(),
        label: "chk2".into(),
    };
    // Found on a real UDisks2: a label is changed only while the filesystem is not mounted.
    r.refused(
        "the label is not changed while it is mounted",
        act(&bus, relabel.clone()).await,
    );
    r.step("unmount it", unmount(&conn, &fs.block).await);
    settle().await;
    r.step(
        "change the label while it is not mounted",
        act(&bus, relabel).await,
    );
    r.step("the new label is listed", fs_of(&bus, "chk2").await);
    r.step("mount it again", mount(&conn, &fs.block).await);
    settle().await;

    let fs = fs_of(&bus, "chk2").await.unwrap_or(fs);
    if let Some(pin) = r.step("a third disk is offered", offered_pin(&conn, third).await) {
        let add = Action::AddDevice {
            fs: fs.block.clone(),
            guard: guard.clone(),
            member: pin,
        };
        r.step("add the third disk", act(&bus, add).await);
        let grown = fs_of(&bus, "chk2").await;
        r.check(
            "the filesystem has three devices",
            grown.as_ref().is_ok_and(|f| f.members.len() == 3),
            format!("{grown:?}"),
        );
        if let Ok(grown) = grown {
            let last = grown
                .members
                .iter()
                .find(|m| &m.device == third)
                .map(|m| m.block.clone());
            let remove = Action::RemoveDevice {
                fs: grown.block.clone(),
                guard: guard.clone(),
                block: last.unwrap_or_default(),
            };
            r.step("take the third disk out again", act(&bus, remove).await);
            let shrunk = fs_of(&bus, "chk2").await;
            r.check(
                "it has two devices again",
                shrunk.as_ref().is_ok_and(|f| f.members.len() == 2),
                format!("{shrunk:?}"),
            );
        }
    }

    let fs = fs_of(&bus, "chk2").await.unwrap_or(fs);
    for sub in fs
        .subvolumes
        .iter()
        .filter(|s| s.path.starts_with("data"))
        .rev()
    {
        let pin = SubvolumePin {
            id: sub.id,
            path: sub.path.clone(),
        };
        let remove = Action::RemoveSubvolume {
            fs: fs.block.clone(),
            guard: guard.clone(),
            subvolume: pin,
        };
        r.step(
            &format!("remove the subvolume {}", sub.path),
            act(&bus, remove).await,
        );
    }
    let fs = fs_of(&bus, "chk2").await.unwrap_or(fs);
    r.check(
        "no subvolume of ours is left",
        !fs.subvolumes.iter().any(|s| s.path.starts_with("data")),
        format!("{:?}", fs.subvolumes),
    );

    let stale = Action::SetLabel {
        fs: fs.block.clone(),
        guard: FsGuard {
            uuid: "not-the-uuid".into(),
        },
        label: "x".into(),
    };
    r.refused(
        "a filesystem that is not the one chosen is not changed",
        act(&bus, stale).await,
    );
}
