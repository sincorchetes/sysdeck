use super::*;
use sysdeck_core::rates::Rates;

fn unit(name: &str) -> UnitUsage {
    UnitUsage {
        name: name.into(),
        ..UnitUsage::default()
    }
}

fn names(units: &[UnitUsage]) -> Vec<&str> {
    units.iter().map(|u| u.name.as_str()).collect()
}

#[test]
fn the_keys_cycle_in_order_and_wrap() {
    let mut key = SortKey::default();
    assert_eq!(key, SortKey::Cpu);
    let mut seen = vec![key];
    for _ in 0..SortKey::ALL.len() {
        key = key.next();
        seen.push(key);
    }
    assert_eq!(
        seen,
        [
            SortKey::Cpu,
            SortKey::Memory,
            SortKey::Tasks,
            SortKey::Io,
            SortKey::Net,
            SortKey::Name,
            SortKey::Cpu
        ]
    );
}

/// A unit moving `read` and `write` bytes a second over the disk, `inn` and `out` over the
/// network; none for a figure that is not known.
fn moving(
    name: &str,
    read: Option<f64>,
    write: Option<f64>,
    inn: Option<f64>,
    out: Option<f64>,
) -> UnitUsage {
    UnitUsage {
        rates: Rates {
            io_read: read,
            io_write: write,
            net_in: inn,
            net_out: out,
        },
        ..unit(name)
    }
}

#[test]
fn the_disk_goes_by_how_fast_it_moves_now_reads_and_writes_together() {
    let mut units = [
        moving("slow", Some(1.0), Some(2.0), None, None),
        moving("writer", None, Some(500.0), None, None),
        moving("reader", Some(900.0), Some(0.0), None, None),
        moving("unknown", None, None, None, None),
    ];

    sort(&mut units, SortKey::Io);

    assert_eq!(names(&units), ["reader", "writer", "slow", "unknown"]);
}

#[test]
fn the_network_goes_by_how_fast_it_moves_now_in_and_out_together() {
    let mut units = [
        moving("quiet", None, None, Some(1.0), Some(1.0)),
        moving("downloader", None, None, Some(5000.0), None),
        moving("both", None, None, Some(100.0), Some(100.0)),
        moving("not-counted", Some(9999.0), None, None, None),
    ];

    sort(&mut units, SortKey::Net);

    assert_eq!(
        names(&units),
        ["downloader", "both", "quiet", "not-counted"]
    );
}

#[test]
fn the_totals_since_boot_do_not_decide_the_order() {
    let mut units = [
        UnitUsage {
            io_write_bytes: Some(1 << 40),
            ..moving("old-hog", Some(0.0), Some(0.0), None, None)
        },
        UnitUsage {
            io_write_bytes: Some(1),
            ..moving("busy-now", Some(0.0), Some(1000.0), None, None)
        },
    ];

    sort(&mut units, SortKey::Io);

    assert_eq!(names(&units), ["busy-now", "old-hog"]);
}

#[test]
fn cpu_goes_from_the_busiest_and_unmeasured_services_go_last() {
    let mut units = [unit("none"), unit("low"), unit("high")];
    units[1].cpu_percent = Some(1.5);
    units[2].cpu_percent = Some(80.0);
    sort(&mut units, SortKey::Cpu);
    assert_eq!(names(&units), ["high", "low", "none"]);
}

#[test]
fn memory_and_tasks_go_from_the_biggest() {
    let mut units = [unit("a"), unit("b"), unit("c")];
    units[0].memory_bytes = Some(10);
    units[1].memory_bytes = Some(30);
    units[2].memory_bytes = None;
    units[0].tasks = Some(9);
    units[1].tasks = Some(1);
    units[2].tasks = Some(5);

    sort(&mut units, SortKey::Memory);
    assert_eq!(names(&units), ["b", "a", "c"]);
    sort(&mut units, SortKey::Tasks);
    assert_eq!(names(&units), ["a", "c", "b"]);
}

#[test]
fn name_goes_from_a_to_z() {
    let mut units = [unit("sshd"), unit("avahi"), unit("cron")];
    sort(&mut units, SortKey::Name);
    assert_eq!(names(&units), ["avahi", "cron", "sshd"]);
}

#[test]
fn ties_are_broken_by_name() {
    let mut units = [unit("b"), unit("a"), unit("c")];
    for u in &mut units {
        u.memory_bytes = Some(4);
    }
    sort(&mut units, SortKey::Memory);
    assert_eq!(names(&units), ["a", "b", "c"]);
}
