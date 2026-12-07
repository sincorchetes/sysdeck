use super::*;

fn empty_block(path: &str, device: &str, size: u64) -> Block {
    Block {
        object_path: path.into(),
        device: device.into(),
        drive: None,
        size,
        read_only: false,
        hint_system: false,
        id_usage: String::new(),
        id_type: String::new(),
        label: String::new(),
        uuid: String::new(),
        table_type: None,
        partition: None,
        has_filesystem: false,
        mounts: Vec::new(),
        space: None,
        has_swap: false,
        swap_active: false,
        is_encrypted: false,
        cleartext: None,
        crypto_backing: None,
    }
}

fn part_block(path: &str, dev: &str, table: &str, num: u32, offset: u64, size: u64) -> Block {
    let mut b = empty_block(path, dev, size);
    b.partition = Some(PartitionInfo {
        number: num,
        offset,
        size,
        name: String::new(),
        part_uuid: String::new(),
        table_block: table.into(),
        is_container: false,
    });
    b
}

#[test]
fn external_strings_are_cleaned_and_short_names_extracted() {
    assert_eq!(clean("USB\x1b[31m\nDisk"), "USB?[31m?Disk");
    let b = empty_block(
        "/org/freedesktop/UDisks2/block_devices/nvme0n1p2",
        "/dev/nvme0n1p2",
        0,
    );
    assert_eq!(b.short_name(), "nvme0n1p2");
}

#[test]
fn free_space_gaps_and_max_resize_follow_one_mib_alignment() {
    let mib = ALIGN;
    let mut disk = empty_block("/d/sda", "/dev/sda", 100 * mib);
    disk.table_type = Some("gpt".into());
    // Partition 1 at 10 MiB..30 MiB -> gap before (1..10 = 9 MiB) and after (30..99 = 69 MiB).
    let p1 = part_block("/d/sda1", "/dev/sda1", "/d/sda", 1, 10 * mib, 20 * mib);
    let snap = Snapshot {
        drives: Vec::new(),
        blocks: vec![disk.clone(), p1.clone()],
    };
    let gaps = snap.gaps_of(&disk);
    assert_eq!(gaps.len(), 2);
    assert_eq!((gaps[0].offset, gaps[0].size), (mib, 9 * mib));
    assert_eq!((gaps[1].offset, gaps[1].size), (30 * mib, 69 * mib));
    assert_eq!(snap.max_resize_of(&p1), 89 * mib);
}

#[test]
fn space_percentage_never_overflows_or_divides_by_zero() {
    assert_eq!(
        Space {
            total: 0,
            available: 0
        }
        .percent_used(),
        0
    );
    let s = Space {
        total: 1000,
        available: 250,
    };
    assert_eq!(s.used(), 750);
    assert_eq!(s.percent_used(), 75);
}
