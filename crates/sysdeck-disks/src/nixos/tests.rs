use super::*;

fn base_block() -> Block {
    Block {
        object_path: "/org/freedesktop/UDisks2/block_devices/sdb1".into(),
        device: "/dev/sdb1".into(),
        drive: None,
        size: 0,
        read_only: false,
        hint_system: false,
        id_usage: "filesystem".into(),
        id_type: "ext4".into(),
        label: "data".into(),
        uuid: "abcd-1234".into(),
        table_type: None,
        partition: None,
        has_filesystem: true,
        mounts: vec!["/mnt/data".into()],
        space: None,
        has_swap: false,
        swap_active: false,
        is_encrypted: false,
        cleartext: None,
        crypto_backing: None,
    }
}

#[test]
fn mounted_filesystem_and_luks_backing_render_by_uuid() {
    let mut luks = base_block();
    luks.object_path = "/org/freedesktop/UDisks2/block_devices/sdb1".into();
    luks.is_encrypted = true;
    luks.mounts.clear();
    luks.uuid = "9999-aaaa".into();

    let mut clear = base_block();
    clear.object_path = "/org/freedesktop/UDisks2/block_devices/dm_0".into();
    clear.crypto_backing = Some(luks.object_path.clone());

    let snap = Snapshot {
        drives: Vec::new(),
        blocks: vec![luks.clone(), clear.clone()],
    };
    assert_eq!(config(&snap, &clear, false), None);
    let text = config(&snap, &clear, true).unwrap();
    assert!(
        text.contains("boot.initrd.luks.devices.luks-9999-aaaa = { device = \"/dev/disk/by-uuid/9999-aaaa\"; };"),
        "{text}"
    );
    assert!(
        text.contains("fileSystems.\"/mnt/data\" = { device = \"/dev/disk/by-uuid/abcd-1234\"; fsType = \"ext4\"; };"),
        "{text}"
    );
}

#[test]
fn swap_and_bad_uuids_are_handled_safely() {
    let mut swap = base_block();
    swap.mounts.clear();
    swap.has_swap = true;
    swap.id_type = "swap".into();
    let snap = Snapshot::default();
    let text = config(&snap, &swap, true).unwrap();
    assert!(text.contains("swapDevices = ["), "{text}");

    swap.uuid = "evil\"; system = \"bad".into();
    assert_eq!(config(&snap, &swap, true), None);
}
