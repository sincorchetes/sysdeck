//! Counts of a hostile profile: at the limit, one over, and far over.

mod common;

use common::{WINDOWS11, host};
use sysdeck_machine_spec::limits::MAX_PROFILE_BYTES;
use sysdeck_machine_spec::{SpecError, load};

fn refused(text: &str) -> SpecError {
    match load(text.as_bytes(), &host()) {
        Err(error) => error,
        Ok(_) => panic!("expected a refusal"),
    }
}

fn many(table: &str, entry: &str, count: usize) -> String {
    let mut text = WINDOWS11.to_owned();
    for _ in 0..count {
        text.push_str(&format!("\n[[{table}]]\n{entry}"));
    }
    text
}

fn with_n(table: &str, count: usize, entry: impl Fn(usize) -> String) -> String {
    (0..count).fold(WINDOWS11.to_owned(), |text, i| {
        format!("{text}\n[[{table}]]\n{}", entry(i))
    })
}

fn at_the_limit_and_one_over(
    table: &str,
    what: &str,
    max: usize,
    already: usize,
    entry: impl Fn(usize) -> String,
) {
    let at = with_n(table, max - already, &entry);
    assert!(
        load(at.as_bytes(), &host()).is_ok(),
        "{max} {what} must load"
    );
    let over = with_n(table, max - already + 1, &entry);
    assert!(
        matches!(refused(&over), SpecError::TooMany { max: m, .. } if m == max),
        "{what}"
    );
}

#[test]
fn every_count_is_bounded_at_the_limit_and_one_over() {
    // The example has three disks and one network already.
    at_the_limit_and_one_over("disks", "disks", 32, 3, |i| {
        format!(
            "id = \"d{i}\"\nbus = \"virtio\"\nsource = {{ new = {{ pool = \"p\", format = \"raw\", size = \"1GiB\" }} }}"
        )
    });
    at_the_limit_and_one_over("networks", "networks", 16, 1, |_| {
        "type = \"nat\"\nnetwork = \"default\"".to_owned()
    });
    at_the_limit_and_one_over("shared_folders", "shared folders", 16, 0, |i| {
        format!("tag = \"t{i}\"\nhost_path = \"~/s{i}\"")
    });
    at_the_limit_and_one_over("host_devices", "host devices", 16, 0, |i| {
        format!("usb = \"0000:{i:04x}\"")
    });
}

#[test]
fn the_boot_list_has_three_entries_at_most() {
    let boot = |list: &str| WINDOWS11.replacen("[\"cdrom\", \"disk\"]", list, 1);
    assert!(
        load(
            boot("[\"cdrom\", \"disk\", \"network\"]").as_bytes(),
            &host()
        )
        .is_ok()
    );
    let error = refused(&boot("[\"cdrom\", \"disk\", \"network\", \"disk\"]"));
    assert!(matches!(
        error,
        SpecError::TooMany {
            what: "boot entries",
            max: 3
        }
    ));
}

#[test]
fn a_hundred_thousand_disks_do_not_fit_and_are_not_allocated() {
    let text = many(
        "disks",
        "id = \"a\"\nbus = \"virtio\"\nsource = { file = { path = \"/a\" } }",
        100_000,
    );
    assert!(matches!(refused(&text), SpecError::TooLarge { .. }));
    let small = many(
        "disks",
        "id=\"a\"\nbus=\"sata\"\nsource={volume={pool=\"p\",name=\"a\"}}",
        2_500,
    );
    assert!(small.len() < MAX_PROFILE_BYTES);
    assert!(matches!(refused(&small), SpecError::TooMany { .. }));
}
