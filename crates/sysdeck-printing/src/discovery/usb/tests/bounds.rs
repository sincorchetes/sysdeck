//! The bounds of the reading: sizes, counts and names.

use super::*;

#[test]
fn hostile_values_are_neutralized_and_bounded() {
    let tree = Tree::new();
    tree.device("1-1", ("0001", "0002"), (1, 2));
    tree.interface("1-1:1.0", "07");
    tree.write(
        "1-1",
        "manufacturer",
        "Evil\u{1b}]52;c;AAA\u{7}\u{202e}Co\n",
    );
    tree.write("1-1", "product", "x".repeat(1 << 20));
    tree.write("1-1", "serial", b"ab\xff\xfecd");
    tree.write(
        "1-1:1.0",
        "ieee1284_id",
        format!("MFG:A;MDL:{};", "m".repeat(1 << 20)),
    );
    let printer = &scan(&tree.roots())[0];
    let shown = printer.manufacturer.as_ref().unwrap().as_str();
    assert!(
        !shown.contains(['\u{1b}', '\u{7}', '\u{202e}']),
        "{shown:?}"
    );
    assert!(printer.product.as_ref().unwrap().as_str().chars().count() <= TEXT_WIDTH);
    assert!(printer.serial.as_ref().unwrap().as_str().starts_with("ab"));
    assert!(printer.device_id.as_ref().unwrap().as_str().chars().count() <= TEXT_WIDTH);
}

#[test]
fn an_attribute_is_read_up_to_two_kibibytes_only() {
    let tree = Tree::new();
    tree.write("probe", "big", "a".repeat(ATTRIBUTE_BYTES as usize + 100));
    let path = tree.roots().sys.join("bus/usb/devices/probe/big");
    assert_eq!(attribute(&path).unwrap().len(), ATTRIBUTE_BYTES as usize);
    tree.write("probe", "blank", "  \n\t");
    assert_eq!(attribute(&path.with_file_name("blank")), None);
    assert_eq!(attribute(&path.with_file_name("missing")), None);
}

#[test]
fn a_database_file_is_read_up_to_64_kibibytes_only() {
    let tree = Tree::new();
    let mut text = "E:EARLY=1\n".to_owned();
    text.push_str(&"#".repeat(UDEV_BYTES as usize));
    text.push_str("\nE:LATE=2\n");
    tree.udev(0, &text);
    let keys = database(&tree.roots().udev, 1, 1);
    assert_eq!(keys.get("EARLY").map(String::as_str), Some("1"));
    assert!(!keys.contains_key("LATE"));
}

#[test]
fn a_database_file_of_several_kibibytes_is_read_whole() {
    let tree = Tree::new();
    let mut text = "E:EARLY=1\n".to_owned();
    text.push_str(&"#".repeat(8 * 1024));
    text.push_str("\nE:LATE=2\n");
    tree.udev(0, &text);
    let keys = database(&tree.roots().udev, 1, 1);
    assert_eq!(keys.get("LATE").map(String::as_str), Some("2"));
}

#[test]
fn no_more_than_thirty_two_printers_are_kept() {
    let tree = Tree::new();
    for n in 0..40 {
        let name = format!("1-{n}");
        tree.device(&name, ("0001", "0001"), (1, n + 2));
        tree.interface(&format!("{name}:1.0"), "07");
    }
    assert_eq!(scan(&tree.roots()).len(), MOST_USB);
}

#[test]
fn names_of_sysfs_are_one_safe_path_component() {
    for good in ["1-4", "1-4.2", "1-4.2:1.0", "usb1"] {
        assert!(valid_name(good), "{good}");
    }
    for bad in [
        "",
        "..",
        "..:1",
        "a..b",
        "../x",
        "a/b",
        "a b",
        "a\n",
        &"a".repeat(65),
    ] {
        assert!(!valid_name(bad), "{bad:?}");
    }
    assert!(!valid_name("a/b") && !valid_name("é"));
    assert!(valid_name(&"a".repeat(64)));
}
