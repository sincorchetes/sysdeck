//! Hostile TOML: every case is an `Err` with a short message, never a panic and never a huge allocation.

mod common;

use common::{WINDOWS11, host, with};
use sysdeck_machine_spec::limits::MAX_PROFILE_BYTES;
use sysdeck_machine_spec::{SpecError, load};

fn refused(text: &str) -> SpecError {
    match load(text.as_bytes(), &host()) {
        Err(error) => error,
        Ok(_) => panic!("expected a refusal for {:?}", &text[..text.len().min(80)]),
    }
}

/// The windows11 profile with the first occurrence of `from` replaced.
fn edited(from: &str, to: &str) -> String {
    assert!(WINDOWS11.contains(from), "{from:?} is not in the example");
    WINDOWS11.replacen(from, to, 1)
}

#[test]
fn size_bound_is_exact() {
    let padding = MAX_PROFILE_BYTES - WINDOWS11.len() - 1;
    let at = format!("{WINDOWS11}#{}", "a".repeat(padding));
    assert_eq!(at.len(), MAX_PROFILE_BYTES);
    assert!(load(at.as_bytes(), &host()).is_ok());
    assert!(matches!(
        refused(&format!("{at}a")),
        SpecError::TooLarge { .. }
    ));
    assert!(matches!(
        refused(&"a".repeat(10 * 1024 * 1024)),
        SpecError::TooLarge { .. }
    ));
}

#[test]
fn deep_nesting_is_refused_without_overflowing_the_stack() {
    for depth in [9, 100, 5_000, 100_000] {
        let arrays = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        let tables = format!("{}1{}", "{ a = ".repeat(depth), " }".repeat(depth));
        for hostile in [
            with(WINDOWS11, &format!("x = {arrays}")),
            with(WINDOWS11, &format!("x = {tables}")),
        ] {
            let error = refused(&hostile);
            assert!(
                matches!(
                    error,
                    SpecError::TooDeep { .. } | SpecError::Toml(_) | SpecError::TooLarge { .. }
                ),
                "depth {depth}: {error}"
            );
        }
    }
    let table_path = format!(
        "[{}]\n",
        (0..10)
            .map(|i| format!("t{i}"))
            .collect::<Vec<_>>()
            .join(".")
    );
    assert!(matches!(
        refused(&with(WINDOWS11, &table_path)),
        SpecError::TooDeep { max: 8 }
    ));
}

#[test]
fn duplicate_keys_and_tables_are_refused() {
    assert!(matches!(
        refused(&edited(
            "name = \"win11-dev\"",
            "name = \"a\"\nname = \"b\""
        )),
        SpecError::Toml(_)
    ));
    assert!(matches!(
        refused(&with(WINDOWS11, "[memory]\nsize = \"1GiB\"")),
        SpecError::Toml(_)
    ));
    assert!(matches!(
        refused(&with(WINDOWS11, "schema = 1")),
        SpecError::Toml(_)
    ));
}

#[test]
fn wrong_types_are_refused() {
    for (from, to) in [
        ("name = \"win11-dev\"", "name = 5"),
        ("size = \"8GiB\"", "size = 8"),
        ("size = \"8GiB\"", "size = [\"8GiB\"]"),
        ("cores = 4", "cores = \"4\""),
        ("cores = 4", "cores = 4.5"),
        ("cores = 4", "cores = -1"),
        ("cores = 4", "cores = 4294967300"),
        ("cores = 4", "cores = 9223372036854775807"),
        ("balloon = true", "balloon = \"yes\""),
        ("boot = [\"cdrom\", \"disk\"]", "boot = \"cdrom\""),
        ("boot = [\"cdrom\", \"disk\"]", "boot = [\"floppy\"]"),
        ("secure_boot = true", "secure_boot = 1"),
        ("[memory]", "memory = 1\n[memory2]"),
        ("usb_redirect = 2", "usb_redirect = true"),
        ("type = \"uefi\"", "type = \"UEFI\""),
        ("version = \"2.0\"", "version = 2.0"),
        ("mac = \"auto\"", "mac = true"),
    ] {
        assert!(
            matches!(refused(&edited(from, to)), SpecError::Toml(_)),
            "{from} -> {to}"
        );
    }
}

#[test]
fn unknown_fields_are_refused_at_every_level() {
    for extra in [
        "qemu_commandline = \"-snapshot\"",
        "extra = \"<qemu:commandline/>\"",
        "xml = \"<domain/>\"",
        "[firmware.nvram]\npath = \"/etc/passwd\"",
        "[cpu.pinning]\ncpus = \"0-3\"",
        "[memory.hugepages]\nsize = \"2MiB\"",
        "[channels.exec]\nrun = \"sh\"",
        "[graphics.password]\nvalue = \"x\"",
        "[[disks.extra]]\nx = 1",
        "[[networks]]\ntype = \"nat\"\nnetwork = \"default\"\nscript = \"/bin/sh\"",
        "[[shared_folders]]\ntag = \"a\"\nhost_path = \"~/a\"\nexec = true",
        "[[host_devices]]\nusb = \"046d:c52b\"\nmanaged = false",
        "[[host_devices]]\nscsi = \"0:0:0:0\"",
    ] {
        assert!(
            matches!(refused(&with(WINDOWS11, extra)), SpecError::Toml(_)),
            "{extra}"
        );
    }
}

#[test]
fn schema_must_be_the_integer_one() {
    for line in [
        "schema = 2",
        "schema = 0",
        "schema = -1",
        "schema = \"1\"",
        "schema = 1.0",
        "schema = true",
        "schema = 99999999999999999",
    ] {
        assert_eq!(
            refused(&edited("schema = 1", line)),
            SpecError::Schema,
            "{line}"
        );
    }
    assert_eq!(
        refused(&WINDOWS11.replacen("schema = 1\n", "", 1)),
        SpecError::Schema
    );
    assert!(refused("").to_string().contains("schema"));
}

#[test]
fn date_times_are_refused_wherever_they_hide() {
    for value in ["1979-05-27T07:32:00Z", "1979-05-27", "07:32:00"] {
        let as_description = edited(
            "description = \"Windows 11 development machine\"",
            &format!("description = {value}"),
        );
        assert_eq!(refused(&as_description), SpecError::DateTime, "{value}");
        for place in [format!("x = [{value}]"), format!("x = {{ y = {value} }}")] {
            assert_eq!(
                refused(&with(WINDOWS11, &place)),
                SpecError::DateTime,
                "{place}"
            );
        }
    }
    assert_eq!(
        refused(&with(WINDOWS11, "when = 1979-05-27")),
        SpecError::DateTime
    );
}

#[test]
fn control_characters_are_refused() {
    for hostile in [
        edited("name = \"win11-dev\"", "name = \"a\\u0000b\""),
        edited("name = \"win11-dev\"", "name = \"a\\u001bb\""),
        edited("name = \"win11-dev\"", "name = \"a\\u202Eb\""),
        edited("Windows 11 development machine", "line\\nbreak"),
        edited("Windows 11 development machine", "esc\\u001b[2J"),
        edited("Windows 11 development machine", "bidi\\u2066x"),
        edited("Windows 11 development machine", "zero\\u200Bwidth"),
    ] {
        assert!(
            matches!(refused(&hostile), SpecError::Toml(_)),
            "{hostile:.60}"
        );
    }
    for raw in ["\0", "\x1b", "\u{202E}", "\u{7f}", "\u{85}"] {
        assert_eq!(
            refused(&edited("win11-dev", &format!("a{raw}b"))),
            SpecError::ControlCharacter,
            "{raw:?}"
        );
    }
    assert!(matches!(
        load(&[0xff, 0xfe, 0x00], &host()),
        Err(SpecError::NotUtf8)
    ));
}

#[test]
fn names_that_try_to_become_markup_or_paths_are_refused() {
    for name in [
        "</name><qemu:commandline>",
        "a/b",
        "..",
        "a&amp;b",
        "a\\\"b",
        "-snapshot",
        "a b",
        "caf\u{e9}",
        "",
        "~",
    ] {
        assert!(
            matches!(refused(&edited("win11-dev", name)), SpecError::Toml(_)),
            "{name:?}"
        );
    }
    assert!(matches!(
        refused(&edited("win11-dev", &"a".repeat(65))),
        SpecError::Toml(_)
    ));
}

#[test]
fn absurd_numbers_are_refused() {
    for size in [
        "1000000000000000000MiB",
        "18446744073709551616B",
        "99999999999999999999999TiB",
        "4097TiB",
        "0GiB",
        "-8GiB",
        "8 GiB",
        "1e9B",
    ] {
        assert!(
            matches!(refused(&edited("8GiB", size)), SpecError::Toml(_)),
            "{size}"
        );
    }
    for memory in ["15MiB", "5TiB", "1TiB1B"] {
        assert!(
            matches!(
                refused(&edited("8GiB", memory)),
                SpecError::Toml(_) | SpecError::Invalid { .. }
            ),
            "{memory}"
        );
    }
    assert!(load(edited("8GiB", "16MiB").as_bytes(), &host()).is_ok());
    assert!(load(edited("8GiB", "4TiB").as_bytes(), &host()).is_ok());
    assert!(matches!(
        refused(&edited(
            "size = \"80GiB\"",
            "size = \"1000000000000000000MiB\""
        )),
        SpecError::Toml(_)
    ));
    assert!(matches!(
        refused(&edited("size = \"80GiB\"", "size = \"512B\"")),
        SpecError::Invalid { .. }
    ));
    let big_cpu = edited(
        "sockets = 1\ncores = 4\nthreads = 2",
        "sockets = 16\ncores = 512\nthreads = 8",
    );
    assert!(matches!(refused(&big_cpu), SpecError::Invalid { .. }));
    for (from, to) in [
        ("sockets = 1", "sockets = 17"),
        ("cores = 4", "cores = 513"),
        ("threads = 2", "threads = 9"),
        ("sockets = 1", "sockets = 0"),
        ("usb_redirect = 2", "usb_redirect = 5"),
    ] {
        assert!(
            matches!(refused(&edited(from, to)), SpecError::Toml(_)),
            "{to}"
        );
    }
}
