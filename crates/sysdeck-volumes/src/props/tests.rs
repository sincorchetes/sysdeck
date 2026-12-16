use zbus::Variant;

use super::*;

/// A property made of any value, as the bus would give it.
pub(crate) fn var<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().unwrap()
}

pub(crate) fn props(list: Vec<(&str, OwnedVariant)>) -> Properties {
    list.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

pub(crate) fn path(text: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(text).unwrap()
}

#[test]
fn text_is_cleaned_and_cut() {
    assert_eq!(clean("a\u{7}b\nc"), "a b c");
    assert_eq!(clean(&"x".repeat(500)).chars().count(), MAX_TEXT);
    let p = props(vec![("Name", var("evil\u{1b}[2J"))]);
    assert_eq!(str_prop(&p, "Name"), "evil [2J");
}

#[test]
fn a_property_of_another_type_or_missing_is_nothing() {
    let p = props(vec![("Size", var("not a number")), ("Name", var(5_u32))]);
    assert_eq!(u64_prop(&p, "Size"), None);
    assert_eq!(str_prop(&p, "Name"), "");
    assert_eq!(u32_prop(&p, "Missing"), None);
    assert!(!bool_prop(&p, "Missing"));
    assert_eq!(f64_prop(&p, "Missing"), None);
}

#[test]
fn typed_properties_are_read() {
    let p = props(vec![
        ("Size", var(4096_u64)),
        ("Degraded", var(2_u32)),
        ("Done", var(0.5_f64)),
        ("Running", var(true)),
    ]);
    assert_eq!(u64_prop(&p, "Size"), Some(4096));
    assert_eq!(u32_prop(&p, "Degraded"), Some(2));
    assert_eq!(f64_prop(&p, "Done"), Some(0.5));
    assert!(bool_prop(&p, "Running"));
}

#[test]
fn a_path_of_nothing_is_nothing() {
    let p = props(vec![
        ("A", var(path("/"))),
        ("B", var(path("/org/freedesktop/UDisks2/mdraid/x"))),
        ("C", var(7_u32)),
    ]);
    assert_eq!(obj_prop(&p, "A"), None);
    assert_eq!(
        obj_prop(&p, "B").as_deref(),
        Some("/org/freedesktop/UDisks2/mdraid/x")
    );
    assert_eq!(obj_prop(&p, "C"), None);
    assert_eq!(obj_prop(&p, "D"), None);
}

#[test]
fn byte_strings_end_at_their_first_nul() {
    let p = props(vec![
        ("Device", var(b"/dev/md0\0junk".to_vec())),
        (
            "Mounts",
            var(vec![b"/mnt\0".to_vec(), vec![0], b"/srv\0x".to_vec()]),
        ),
    ]);
    assert_eq!(cstr_prop(&p, "Device"), "/dev/md0");
    assert_eq!(cstr_list_prop(&p, "Mounts"), ["/mnt", "/srv"]);
    assert_eq!(cstr_prop(&p, "Nothing"), "");
    assert!(cstr_list_prop(&p, "Nothing").is_empty());
}

#[test]
fn a_list_is_cut_at_its_limit() {
    let many = vec![b"/x\0".to_vec(); MAX_LIST + 10];
    let p = props(vec![("Mounts", var(many))]);
    assert_eq!(cstr_list_prop(&p, "Mounts").len(), MAX_LIST);
}

#[test]
fn only_the_paths_of_udisks_are_taken() {
    assert!(valid_block_path(
        "/org/freedesktop/UDisks2/block_devices/sda"
    ));
    assert!(!valid_block_path("/org/freedesktop/UDisks2/block_devices/"));
    assert!(!valid_block_path("/org/freedesktop/UDisks2/drives/x"));
    assert!(!valid_block_path("/etc/passwd"));
    assert!(valid_raid_path("/org/freedesktop/UDisks2/mdraid/abc"));
    assert!(!valid_raid_path("/org/freedesktop/UDisks2/mdraid/"));
    assert!(!valid_raid_path(
        "/org/freedesktop/UDisks2/block_devices/md0"
    ));
}
