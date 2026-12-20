//! `source=` against `vg=`/`lv=` in the two requests that name what is backed up: each source has
//! one spelling, and a line that has two is refused and not read with a rule of precedence.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_snap::{LvmName, RunId, Source, ZfsName};
use sysdeck_backup_wire::{CaptureRequest, CycleRequest, WireError};

fn zfs() -> Source {
    Source::Zfs(ZfsName::new("tank/home").unwrap())
}

fn lvm() -> Source {
    Source::lvm(
        &LvmName::new("vg0").unwrap(),
        &LvmName::new("data").unwrap(),
    )
}

#[test]
fn a_dataset_is_asked_with_source_and_a_volume_as_it_always_was() {
    let dataset = CycleRequest { source: zfs() };
    assert_eq!(dataset.encode(), "cycle source=zfs:tank/home\n");
    assert_eq!(
        CycleRequest { source: lvm() }.encode(),
        "cycle vg=vg0 lv=data\n"
    );
    for request in [dataset, CycleRequest { source: lvm() }] {
        let line = request.encode();
        assert_eq!(CycleRequest::decode(line.trim_end()), Ok(request));
    }
    let capture = |source: Source| CaptureRequest {
        run: RunId::new(0xab),
        source,
    };
    assert_eq!(
        capture(zfs()).encode(),
        "capture run=00000000000000ab source=zfs:tank/home\n"
    );
    assert_eq!(
        capture(lvm()).encode(),
        "capture run=00000000000000ab vg=vg0 lv=data\n"
    );
    for request in [capture(zfs()), capture(lvm())] {
        let line = request.encode();
        assert_eq!(CaptureRequest::decode(line.trim_end()), Ok(request));
    }
}

#[test]
fn a_line_with_both_forms_or_half_of_one_is_refused_in_every_order() {
    let run = "run=00000000000000ab";
    let bad = [
        "vg=vg0 lv=data source=zfs:tank/home",
        "source=zfs:tank/home vg=vg0 lv=data",
        "vg=vg0 source=zfs:tank/home lv=data",
        "source=zfs:tank/home lv=data",
        "source=zfs:tank/home source=zfs:tank/home",
        "vg=vg0",
        "lv=data vg=vg0",
        "source=zfs:tank/home vg=vg0",
        "",
    ];
    for fields in bad {
        let cycle = format!("cycle {fields}");
        assert!(CycleRequest::decode(cycle.trim_end()).is_err(), "{cycle}");
        let capture = format!("capture {run} {fields}");
        assert!(
            CaptureRequest::decode(capture.trim_end()).is_err(),
            "{capture}"
        );
    }
}

#[test]
fn source_is_only_for_a_dataset_so_a_volume_has_one_spelling() {
    for value in [
        "vg0/data",
        "tank/home",
        "zfs:",
        "zfs:-x/y",
        "zfs:tank/../x",
        "ZFS:tank/home",
    ] {
        let line = format!("cycle source={value}");
        assert!(
            matches!(CycleRequest::decode(&line), Err(WireError::Malformed(_))),
            "{line}"
        );
    }
}

#[test]
fn a_dataset_that_is_not_one_is_refused_in_the_request_that_names_it() {
    let line = format!("cycle source=zfs:{}", "a/".repeat(200));
    assert!(CycleRequest::decode(&line).is_err());
    assert!(CycleRequest::decode("cycle source=zfs:tank/home\u{e9}").is_err());
    assert!(CycleRequest::decode("cycle source=zfs:tank/home extra=1").is_err());
}

#[test]
fn a_subvolume_is_not_a_source_of_the_requests_until_its_layer_is_on() {
    let uuid = "3b2c7e0a-91d4-4f6b-8a15-0c9e7d2f4b61";
    let line = format!("cycle source=btrfs:{uuid}/@home");
    assert!(
        matches!(CycleRequest::decode(&line), Err(WireError::Malformed(_))),
        "{line}"
    );
    let capture = format!("capture run=00000000000000ab source=btrfs:{uuid}/@home");
    assert!(CaptureRequest::decode(&capture).is_err());
}
