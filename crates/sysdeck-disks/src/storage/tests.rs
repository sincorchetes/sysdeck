//! Integration tests for the UDisks2 D-Bus client and anti-TOCTOU fresh snapshot verification.

use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;

use super::{
    bus::{ROOT, SERVICE},
    fakes::{Calls, FakeBlock, FakeEncrypted, FakeManager, FakePartition},
    *,
};
use crate::model::{ALIGN, Space};

fn fake_space(_mount: &str) -> Option<Space> {
    Some(Space {
        total: 100 * ALIGN,
        available: 40 * ALIGN,
    })
}

#[tokio::test]
async fn drives_smart_blocks_and_space_are_read_and_rogue_paths_dropped() {
    let bus = PrivateBus::start();
    let mounted = Arc::new(Mutex::new(true));
    let _svc = bus
        .builder()
        .name(SERVICE)
        .serve_at(ROOT, FakeManager(mounted))
        .build()
        .await
        .unwrap();
    let snap = Bus::over(bus.connect().await, fake_space)
        .read()
        .await
        .unwrap();
    assert_eq!(snap.drives[0].model, "SanDisk Ultra?[31m");
    let smart = snap.drives[0].smart.as_ref().unwrap();
    assert_eq!(
        (smart.temperature_c, smart.power_on_hours),
        (Some(37), Some(2))
    );
    assert_eq!(snap.blocks[1].space.unwrap().percent_used(), 60);
}

#[tokio::test]
async fn resize_orders_and_anti_toctou_fresh_guards_abort_when_state_or_uuid_changes() {
    let bus = PrivateBus::start();
    let calls = Calls::default();
    let mounted = Arc::new(Mutex::new(false));
    let part = "/org/freedesktop/UDisks2/block_devices/sdb1";
    let _svc = bus
        .builder()
        .name(SERVICE)
        .serve_at(ROOT, FakeManager(mounted.clone()))
        .serve_at(part, FakeBlock(calls.clone()))
        .serve_at(part, FakePartition(calls.clone()))
        .serve_at(part, FakeEncrypted(calls.clone()))
        .build()
        .await
        .unwrap();
    let client = Bus::over(bus.connect().await, fake_space);
    let guard = TargetGuard {
        device: "/dev/sdb1".into(),
        uuid: "1234-5678".into(),
        size: 100 * ALIGN,
    };
    client
        .act(Action::Mount { block: part.into() })
        .await
        .unwrap();
    client
        .act(Action::Unlock {
            block: part.into(),
            passphrase: "secret".into(),
        })
        .await
        .unwrap();
    client
        .act(Action::ResizePartition {
            partition: part.into(),
            current_size: 100 * ALIGN,
            new_size: 50 * ALIGN,
            has_filesystem: true,
            guard: guard.clone(),
        })
        .await
        .unwrap();
    client
        .act(Action::ResizePartition {
            partition: part.into(),
            current_size: 100 * ALIGN,
            new_size: 150 * ALIGN,
            has_filesystem: true,
            guard: guard.clone(),
        })
        .await
        .unwrap();

    // TOCTOU 1: UUID changed before confirmation completed -> aborted before D-Bus Delete!
    let mut stale_uuid = guard.clone();
    stale_uuid.uuid = "old-uuid".into();
    assert!(
        client
            .act(Action::DeletePartition {
                partition: part.into(),
                guard: stale_uuid,
            })
            .await
            .is_err()
    );
    // TOCTOU 2: Automounter mounted `/dev/sdb1` while user typed `sdb1` -> aborted before Delete!
    *mounted.lock().unwrap() = true;
    assert!(
        client
            .act(Action::DeletePartition {
                partition: part.into(),
                guard,
            })
            .await
            .is_err()
    );
    assert_eq!(
        *calls.lock().unwrap(),
        [
            ("mount".to_owned(), true),
            ("unlock len=6".to_owned(), true),
            (format!("fs_resize {}", 50 * ALIGN), true),
            (format!("part_resize {}", 50 * ALIGN), true),
            (format!("part_resize {}", 150 * ALIGN), true),
            ("fs_resize 0".to_owned(), true),
        ]
    );
}

#[tokio::test]
async fn missing_udisks2_is_reported_as_no_service() {
    let bus = PrivateBus::start();
    let client = Bus::over(bus.connect().await, fake_space);
    assert_eq!(client.read().await, Err(Trouble::NoService));
}
