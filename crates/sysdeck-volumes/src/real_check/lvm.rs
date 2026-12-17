//! LVM: a volume group made and grown, volumes made, grown and given a snapshot, deactivated and
//! activated, and everything taken away, through the bus and the guards of the tab, on a real
//! UDisks2 with its LVM2 module and a real `lvm`.

use super::{Report, offered_pin, settle};
use crate::{
    lvm::{
        bus::Bus,
        model::{Snapshot, Vg},
        storage::{Action, GroupGuard, VolumeGuard},
    },
    storage::Storage,
    udisks::Conn,
};

const GROUP: &str = "chkvg";
const MIB: u64 = 1 << 20;

async fn read(bus: &Bus) -> Result<Snapshot, String> {
    bus.read().await.map_err(|e| format!("{e:?}"))
}

async fn act(bus: &Bus, action: Action) -> Result<(), String> {
    let done = bus.act(action).await.map_err(|e| format!("{e:?}"));
    settle().await;
    done
}

/// The group as it is now.
async fn group_now(bus: &Bus) -> Result<Vg, String> {
    let found = read(bus)
        .await?
        .groups
        .into_iter()
        .find(|g| g.name == GROUP);
    found.ok_or_else(|| format!("no group {GROUP}"))
}

pub async fn run(r: &mut Report, devices: &[String]) {
    let [first, second] = devices else {
        r.check("two devices were given", false, devices.len());
        return;
    };
    let (bus, conn) = (Bus::default(), Conn::default());
    let Some(pin) = r.step(
        &format!("{first} is offered as a free disk"),
        offered_pin(&conn, first).await,
    ) else {
        return;
    };
    let make = Action::CreateGroup {
        name: GROUP.into(),
        members: vec![pin],
    };
    if r.step("make the volume group", act(&bus, make).await)
        .is_none()
    {
        return;
    }
    let Some(vg) = r.step("the group is listed", group(&bus).await) else {
        return;
    };
    println!("group: {vg:?}");
    if let Some(pin) = r.step(
        &format!("{second} is offered as a free disk"),
        offered_pin(&conn, second).await,
    ) {
        r.step(
            "add the second disk",
            act(
                &bus,
                Action::AddDevice {
                    group: vg.path.clone(),
                    member: pin,
                },
            )
            .await,
        );
        let grown = group(&bus).await;
        r.check(
            "the group has two devices",
            grown.as_ref().is_ok_and(|g| g.devices.len() == 2),
            format!("{grown:?}"),
        );
    }

    let vg = group(&bus).await.unwrap_or(vg);
    let make = Action::CreateVolume {
        group: vg.path.clone(),
        name: "chklv".into(),
        size: 64 * MIB,
    };
    r.step("make a volume of 64 MiB", act(&bus, make).await);
    let vg = group(&bus).await.unwrap_or(vg);
    let lv = vg.volumes.iter().find(|v| v.name == "chklv").cloned();
    r.check(
        "the volume is listed and active",
        lv.as_ref().is_some_and(|v| v.active),
        format!("{:?}", vg.volumes),
    );
    let Some(lv) = lv else { return };

    let guard = VolumeGuard {
        uuid: lv.uuid.clone(),
    };
    let grow = Action::GrowVolume {
        volume: lv.path.clone(),
        new_size: 128 * MIB,
        filesystem: None,
        guard: guard.clone(),
    };
    r.step("make the volume bigger", act(&bus, grow).await);
    let vg = group(&bus).await.unwrap_or(vg);
    let grown = vg
        .volumes
        .iter()
        .find(|v| v.name == "chklv")
        .map(|v| v.size);
    r.check(
        "it is 128 MiB",
        grown.is_some_and(|size| size >= 128 * MIB),
        format!("{grown:?}"),
    );

    let snapshot = Action::Snapshot {
        volume: lv.path.clone(),
        name: "chksnap".into(),
        size: 32 * MIB,
    };
    r.step("make a snapshot of the volume", act(&bus, snapshot).await);
    r.step(
        "deactivate the volume",
        act(
            &bus,
            Action::Deactivate {
                volume: lv.path.clone(),
            },
        )
        .await,
    );
    let vg = group(&bus).await.unwrap_or(vg);
    let off = vg
        .volumes
        .iter()
        .find(|v| v.name == "chklv")
        .map(|v| v.active);
    r.check("it is not active", off == Some(false), format!("{off:?}"));
    r.step(
        "activate it again",
        act(
            &bus,
            Action::Activate {
                volume: lv.path.clone(),
            },
        )
        .await,
    );

    let vg = group(&bus).await.unwrap_or(vg);
    let stale = Action::DeleteGroup {
        group: vg.path.clone(),
        guard: GroupGuard {
            uuid: "not-the-uuid".into(),
        },
    };
    r.refused(
        "a group that is not the one chosen is not deleted",
        act(&bus, stale).await,
    );

    for volume in vg.volumes.iter().rev() {
        let guard = VolumeGuard {
            uuid: volume.uuid.clone(),
        };
        let delete = Action::DeleteVolume {
            volume: volume.path.clone(),
            guard,
        };
        r.step(
            &format!("delete the volume {}", volume.name),
            act(&bus, delete).await,
        );
    }
    let vg = group(&bus).await.unwrap_or(vg);
    let delete = Action::DeleteGroup {
        group: vg.path.clone(),
        guard: GroupGuard {
            uuid: vg.uuid.clone(),
        },
    };
    r.step("delete the group", act(&bus, delete).await);
    let gone = group_now(&bus).await;
    r.check(
        "it is not listed once deleted",
        gone.is_err(),
        format!("{gone:?}"),
    );
    let freed = offered_pin(&conn, first).await;
    r.check(
        "its disk is free again",
        freed.is_ok(),
        format!("{freed:?}"),
    );
}

/// The group, waited for: UDisks2 shows what LVM made a moment after it is made (what a person
/// sees is the tab reading again every few seconds).
async fn group(bus: &Bus) -> Result<Vg, String> {
    super::eventually(|| group_now(bus)).await
}
