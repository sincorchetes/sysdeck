//! RAID: an array made, given a spare, checked, stopped, started and deleted,
//! through the bus and the guards of the tab, on a real UDisks2 and a real `mdadm`.

use super::{Report, offered_pin, settle};
use crate::{
    raid::{
        bus::Bus,
        model::{Array, Snapshot},
        storage::{Action, ArrayGuard, SyncAction},
    },
    storage::Storage,
    udisks::Conn,
};

const NAME: &str = "chkraid";

async fn read(bus: &Bus) -> Result<Snapshot, String> {
    bus.read().await.map_err(|e| format!("{e:?}"))
}

async fn act(bus: &Bus, action: Action) -> Result<(), String> {
    let done = bus.act(action).await.map_err(|e| format!("{e:?}"));
    settle().await;
    done
}

/// The array, as it is now (UDisks2 may put the name of the host before the one given).
/// The array as it is now.
async fn array_now(bus: &Bus) -> Result<Array, String> {
    let found = read(bus)
        .await?
        .arrays
        .into_iter()
        .find(|a| a.name.contains(NAME));
    found.ok_or_else(|| format!("no array named {NAME}"))
}

pub async fn run(r: &mut Report, devices: &[String]) {
    let [first, second, spare] = devices else {
        r.check("three devices were given", false, devices.len());
        return;
    };
    let (bus, conn) = (Bus::default(), Conn::default());
    let mut members = Vec::new();
    for device in [first, second] {
        let Some(pin) = r.step(
            &format!("{device} is offered as a free disk"),
            offered_pin(&conn, device).await,
        ) else {
            return;
        };
        members.push(pin);
    }
    let create = Action::Create {
        level: "raid1".into(),
        name: NAME.into(),
        chunk_kib: 0,
        members,
    };
    if r.step("make the raid1 array", act(&bus, create).await)
        .is_none()
    {
        return;
    }
    let Some(made) = r.step("the new array is listed", array(&bus).await) else {
        return;
    };
    println!("array: {made:?}");
    r.check(
        "it is raid1 with two devices",
        made.level == "raid1" && made.devices == 2,
        format!("{made:?}"),
    );
    r.check("it is running", made.running, format!("{made:?}"));

    let check = Action::Sync {
        array: made.path.clone(),
        action: SyncAction::Check,
    };
    // Found on a real system: a check is refused while the array is still making its first copy,
    // as it is just after it is made, and taken once that is done.
    let asked = act(&bus, check).await;
    if made.sync_action == "resync" {
        r.refused("a check is refused while the array is still syncing", asked);
    } else {
        r.step("ask for a check of the array", asked);
    }

    if let Some(pin) = r.step("a spare disk is offered", offered_pin(&conn, spare).await) {
        let add = Action::AddMember {
            array: made.path.clone(),
            member: pin,
        };
        r.step("add the spare disk", act(&bus, add).await);
        let grown = array(&bus).await;
        r.check(
            "the array has the spare disk",
            grown
                .as_ref()
                .is_ok_and(|a| a.members.len() == made.members.len() + 1),
            format!("{grown:?}"),
        );
        if let Ok(grown) = grown {
            let block = grown
                .members
                .iter()
                .find(|m| m.device == *spare)
                .and_then(|m| m.block.clone());
            let remove = Action::RemoveMember {
                array: grown.path.clone(),
                block: block.unwrap_or_default(),
            };
            r.step("take the spare disk out again", act(&bus, remove).await);
        }
    }

    let made = array(&bus).await.unwrap_or(made);
    r.step(
        "stop the array",
        act(
            &bus,
            Action::Stop {
                array: made.path.clone(),
            },
        )
        .await,
    );
    let stopped = array(&bus).await;
    r.check(
        "it is stopped",
        stopped.as_ref().is_ok_and(|a| !a.running),
        format!("{stopped:?}"),
    );
    r.step(
        "start it again",
        act(
            &bus,
            Action::Start {
                array: made.path.clone(),
            },
        )
        .await,
    );

    let stale = Action::Delete {
        array: made.path.clone(),
        guard: ArrayGuard {
            uuid: "not-the-uuid".into(),
            level: made.level.clone(),
        },
    };
    r.refused(
        "an array that is not the one chosen is not deleted",
        act(&bus, stale).await,
    );
    let guard = ArrayGuard {
        uuid: made.uuid.clone(),
        level: made.level.clone(),
    };
    r.step(
        "delete the array",
        act(
            &bus,
            Action::Delete {
                array: made.path.clone(),
                guard,
            },
        )
        .await,
    );
    let gone = array_now(&bus).await;
    r.check(
        "it is not listed once deleted",
        gone.is_err(),
        format!("{gone:?}"),
    );
    let freed = offered_pin(&conn, first).await;
    r.check(
        "its disks are free again",
        freed.is_ok(),
        format!("{freed:?}"),
    );
}

/// The array, waited for, as the group of LVM is.
async fn array(bus: &Bus) -> Result<Array, String> {
    super::eventually(|| array_now(bus)).await
}
