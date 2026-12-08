use std::{fs, path::PathBuf};

use super::*;

pub fn root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("sysdeck-efi-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join(DIR)).unwrap();
    fs::create_dir_all(root.join("proc")).unwrap();
    root
}

pub fn set(root: &Path, name: &str, space: &str, value: &[u8]) {
    let content = [&[6, 0, 0, 0][..], value].concat();
    fs::write(root.join(DIR).join(format!("{name}-{space}")), content).unwrap();
}

pub fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn load_option(active: u8, title: &str) -> Vec<u8> {
    [
        &[active, 0, 0, 0, 4, 0][..],
        &wide(title),
        &[0x7f, 0xff, 4, 0],
    ]
    .concat()
}

#[test]
fn the_firmware_menu_is_read_in_its_order() {
    let root = root("menu");
    set(
        &root,
        "Boot0000",
        GLOBAL,
        &load_option(1, "Linux Boot Manager"),
    );
    set(&root, "Boot0001", GLOBAL, &load_option(0, "Windows\u{1b}"));
    set(&root, "Boot00A0", GLOBAL, &load_option(1, "USB"));
    set(&root, "BootOrder", GLOBAL, &[1, 0, 0, 0, 9, 0]);
    set(&root, "BootCurrent", GLOBAL, &[0, 0]);
    set(&root, "Timeout", GLOBAL, &[5, 0]);
    let got = menu(&root);
    let rows: Vec<_> = got
        .entries
        .iter()
        .map(|e| (e.number, e.title.as_str(), e.active))
        .collect();
    assert_eq!(
        rows,
        [
            (1, "Windows", false),
            (0, "Linux Boot Manager", true),
            (0xA0, "USB", true)
        ]
    );
    assert_eq!(got.order, [1, 0, 9]);
    assert_eq!(
        (got.current, got.next, got.timeout),
        (Some(0), None, Some(5))
    );
}

/// One signature list of `count` signatures of `size` bytes.
fn list(count: u32, size: u32) -> Vec<u8> {
    let total = 28 + count * size;
    let sizes = [total, 0, size].map(u32::to_le_bytes).concat();
    [vec![0; 16], sizes, vec![0; (count * size) as usize]].concat()
}

#[test]
fn signatures_are_counted_across_lists_and_nonsense_stops_the_count() {
    let root = root("keys");
    set(&root, "PK", GLOBAL, &list(1, 40));
    set(&root, "db", DATABASE, &[list(2, 48), list(3, 20)].concat());
    set(
        &root,
        "dbx",
        DATABASE,
        &[list(4, 48), vec![0xff; 40]].concat(),
    );
    let got = keys(&root);
    assert_eq!(
        (got.platform, got.exchange, got.allowed, got.forbidden),
        (1, 0, 5, 4)
    );
    assert!(!got.owner_list);
    for odd in [vec![], vec![0; 27], vec![0; 64], vec![0xff; 64]] {
        assert_eq!(signatures(&odd), 0);
    }
}
