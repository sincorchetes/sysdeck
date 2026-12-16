//! What the keys do on a volume and on a device of a group.

use super::{
    tests::{at, key, press, sent, type_in},
    *,
};
use crate::lvm::storage::{
    VolumeGuard,
    tests::{GROUP, ROOT, block, world},
};

fn home() -> String {
    "/org/freedesktop/UDisks2/lvm2/vg/home".into()
}

#[test]
fn an_active_volume_asks_before_it_is_deactivated_and_an_inactive_one_is_activated_at_once() {
    let mut active = at(world(), 1);
    key(&mut active, 's');
    assert!(active.captures_text() && sent(&mut active).is_empty());
    key(&mut active, 'y');
    assert_eq!(
        sent(&mut active),
        [Action::Deactivate {
            volume: ROOT.into()
        }]
    );
    let mut cancelled = at(world(), 1);
    key(&mut cancelled, 's');
    key(&mut cancelled, 'n');
    assert!(!cancelled.captures_text() && sent(&mut cancelled).is_empty());
    let mut inactive = at(world(), 2);
    key(&mut inactive, 's');
    assert_eq!(sent(&mut inactive), [Action::Activate { volume: home() }]);
}

#[test]
fn a_volume_is_made_bigger_with_its_filesystem_when_it_has_one() {
    let mut bare = at(world(), 1);
    key(&mut bare, 'z');
    type_in(&mut bare, "max");
    press(&mut bare, KeyCode::Enter);
    let grow = |filesystem| Action::GrowVolume {
        volume: ROOT.into(),
        new_size: 200,
        filesystem,
        guard: VolumeGuard {
            uuid: "lv-root".into(),
        },
    };
    assert_eq!(sent(&mut bare), [grow(None)]);
    let mut with = world();
    with.blocks.0[0].id_usage = "filesystem".into();
    let mut panel = at(with, 1);
    key(&mut panel, 'z');
    type_in(&mut panel, "max");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(sent(&mut panel), [grow(Some(block("dm_root").path))]);
    let mut bad = at(world(), 1);
    key(&mut bad, 'z');
    type_in(&mut bad, "0");
    press(&mut bad, KeyCode::Enter);
    assert!(bad.captures_text() && sent(&mut bad).is_empty());
}

#[test]
fn a_snapshot_has_a_name_and_a_size() {
    let mut panel = at(world(), 1);
    key(&mut panel, 'p');
    type_in(&mut panel, "before");
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, "10");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Action::Snapshot {
            volume: ROOT.into(),
            name: "before".into(),
            size: 10
        }]
    );
}

#[test]
fn a_volume_is_deleted_by_typing_its_name() {
    let mut panel = at(world(), 1);
    key(&mut panel, 'x');
    type_in(&mut panel, "root");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Action::DeleteVolume {
            volume: ROOT.into(),
            guard: VolumeGuard {
                uuid: "lv-root".into()
            }
        }]
    );
}

#[test]
fn only_plain_volumes_are_changed() {
    let mut pool = world();
    pool.groups[0].volumes[0].kind = "pool".into();
    for c in ['s', 'z', 'p', 'x'] {
        let mut panel = at(pool.clone(), 1);
        key(&mut panel, c);
        assert!(!panel.captures_text() && sent(&mut panel).is_empty(), "{c}");
        assert!(panel.notice.as_ref().unwrap().contains("plain"), "{c}");
    }
}

#[test]
fn a_device_is_taken_out_or_emptied_after_a_yes() {
    let mut out = at(world(), 4);
    key(&mut out, 'r');
    assert!(out.captures_text());
    key(&mut out, 'y');
    assert_eq!(
        sent(&mut out),
        [Action::RemoveDevice {
            group: GROUP.into(),
            block: block("sdb1").path
        }]
    );
    let mut empty = at(world(), 3);
    key(&mut empty, 'm');
    key(&mut empty, 'y');
    assert_eq!(
        sent(&mut empty),
        [Action::EmptyDevice {
            group: GROUP.into(),
            block: block("sda1").path
        }]
    );
    let mut declined = at(world(), 3);
    key(&mut declined, 'r');
    key(&mut declined, 'n');
    assert!(sent(&mut declined).is_empty());
}
