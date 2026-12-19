#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use common::*;
use sysdeck_backup_snap::*;

#[test]
fn an_origin_is_read_with_its_file_system_its_size_and_the_free_space() {
    let bench = bench_with(&origin_row());
    bench.program("vgs", "  104857600\n", 0);
    bench.program("blkid", "xfs\n", 0);
    let found = bench.runner().inspect(&pin()).unwrap();
    assert_eq!(found.at, pin());
    assert_eq!(
        (found.bytes, found.fs, found.layer),
        (335_544_320, FsKind::Xfs, Layer::Classic)
    );
    assert_eq!((found.vg_free, found.pool), (104_857_600, None));
    let log = bench.log();
    assert!(
        log[0]
            .starts_with("lvs --noheadings --separator | --units b --nosuffix -o vg_name,lv_name,"),
        "{log:?}"
    );
    assert!(log[0].ends_with(" vg0"), "{log:?}");
    assert_eq!(log[1], "blkid -o value -s TYPE /dev/mapper/vg0-data");
    assert_eq!(
        log[2],
        "vgs --noheadings --units b --nosuffix -o vg_free vg0"
    );
}

#[test]
fn a_thin_origin_brings_the_numbers_of_its_pool() {
    let rows = row("tv", 1, "Vwi-aotz--", "", "pool", NO, "")
        + &row("pool", 2, "twi-aotz--", "", "", ["", "45.35", "10.84"], "");
    let bench = bench_with(&rows);
    bench.program("vgs", "1\n", 0);
    bench.program("blkid", "ext4\n", 0);
    let origin = LvRef {
        vg: name("vg0"),
        lv: name("tv"),
        uuid: uuid(1),
    };
    let found = bench.runner().inspect(&origin).unwrap();
    assert_eq!(found.layer, Layer::Thin);
    assert_eq!(found.fs, FsKind::Ext4);
    let pool = found.pool.unwrap();
    assert_eq!(
        (pool.data, pool.meta),
        (Tenths::new(454).unwrap(), Tenths::new(108).unwrap())
    );
}

#[test]
fn what_cannot_be_read_is_an_error_and_never_a_guess() {
    let bench = bench_with(&origin_row());
    bench.program("vgs", "1\n", 0);
    for (out, status) in [("btrfs\n", 0), ("\n", 0), ("xfs\n", 2), ("EXT4\n", 0)] {
        bench.program("blkid", out, status);
        assert_eq!(
            bench.runner().inspect(&pin()),
            Err(RunnerError::Failed),
            "{out:?} {status}"
        );
    }
    bench.program("blkid", "xfs\n", 0);
    for (out, status) in [("lots\n", 0), ("", 0), ("1\n", 5)] {
        bench.program("vgs", out, status);
        assert_eq!(
            bench.runner().inspect(&pin()),
            Err(RunnerError::Failed),
            "{out:?} {status}"
        );
    }
    bench.program("vgs", "1\n", 0);
    bench.program("lvs", "", 0);
    assert_eq!(bench.runner().inspect(&pin()), Err(RunnerError::Gone));
    bench.program("lvs", &origin_row(), 5);
    assert_eq!(bench.runner().inspect(&pin()), Err(RunnerError::Failed));
    bench.program("lvs", &(row("tv", 1, "Vwi-aotz--", "", "pool", NO, "")), 0);
    let thin = LvRef {
        vg: name("vg0"),
        lv: name("tv"),
        uuid: uuid(1),
    };
    assert_eq!(
        bench.runner().inspect(&thin),
        Err(RunnerError::Gone),
        "a pool that is not there"
    );
}

#[test]
fn the_use_of_a_snapshot_is_its_own_for_classic_and_the_pools_for_thin() {
    let bench = bench_with(&row(
        SNAP,
        7,
        "sri-I-s---",
        "data",
        "",
        ["100.00", "", ""],
        "sysdeck_backup",
    ));
    let used = bench.runner().usage(&snap(7)).unwrap();
    assert_eq!(
        used,
        Usage::Classic {
            used: Tenths::percent(100),
            invalid: true
        }
    );
    let healthy = row(
        SNAP,
        7,
        "sri-a-s---",
        "data",
        "",
        ["12.5", "", ""],
        "sysdeck_backup",
    );
    bench.program("lvs", &healthy, 0);
    assert_eq!(
        bench.runner().usage(&snap(7)).unwrap(),
        Usage::Classic {
            used: Tenths::new(125).unwrap(),
            invalid: false
        }
    );
    let unknown = row(SNAP, 7, "sri-a-s---", "data", "", NO, "sysdeck_backup");
    bench.program("lvs", &unknown, 0);
    assert_eq!(
        bench.runner().usage(&snap(7)).unwrap(),
        Usage::Classic {
            used: Tenths::percent(100),
            invalid: false
        },
        "no number is the worst number"
    );
    let thin = row(SNAP, 7, "Vri---tz-k", "tv", "pool", NO, "sysdeck_backup")
        + &row("pool", 9, "twi-aotz--", "", "", ["", "93.0", "50.0"], "");
    bench.program("lvs", &thin, 0);
    let pool = PoolUse {
        data: Tenths::percent(93),
        meta: Tenths::percent(50),
    };
    assert_eq!(bench.runner().usage(&snap(7)).unwrap(), Usage::Thin(pool));
}

#[test]
fn the_list_has_the_snapshots_with_their_tag_and_where_they_are_mounted() {
    let rows = origin_row()
        + &snap_row(7, "sysdeck_backup")
        + &row("mine-snap", 8, "sri-a-s---", "data", "", NO, "")
        + &row("a-b", 9, "sri-a-s---", "x-y", "", NO, "sysdeck_backup");
    let bench = bench_with(&rows);
    bench.mountinfo(&format!(
        "1 2 3:4 / /run/s ro - xfs {DEV_SNAP} ro\n1 2 3:4 / /m ro - ext4 /dev/mapper/vg0-a--b ro\n"
    ));
    let seen = bench.runner().list().unwrap();
    let names: Vec<_> = seen
        .iter()
        .map(|s| (s.lv.as_str(), s.tagged, s.mounted_at.clone()))
        .collect();
    assert_eq!(
        names,
        [
            (SNAP, true, Some("/run/s".into())),
            ("mine-snap", false, None),
            ("a-b", true, Some("/m".into())),
        ]
    );
    let found = bench
        .runner()
        .find(&name("vg0"), &name("mine-snap"))
        .unwrap()
        .unwrap();
    assert_eq!(found.uuid, uuid(8));
    assert_eq!(
        bench.runner().find(&name("vg0"), &name("nope")).unwrap(),
        None
    );
}

#[test]
fn a_command_that_hangs_is_an_error_of_time_and_not_a_hang_of_ours() {
    let bench = Bench::new();
    bench.hang("lvs");
    let mut runner = bench.runner_with(Duration::from_millis(300));
    assert_eq!(runner.inspect(&pin()), Err(RunnerError::TimedOut));
    assert_eq!(runner.list(), Err(RunnerError::TimedOut));
}

#[test]
fn the_pin_of_a_volume_is_read_as_it_is_now() {
    let bench = bench_with(&origin_row());
    assert_eq!(
        bench.runner().resolve(&name("vg0"), &name("data")).unwrap(),
        pin()
    );
    assert_eq!(
        bench.runner().resolve(&name("vg0"), &name("nope")),
        Err(RunnerError::Gone)
    );
}

#[test]
fn a_listing_longer_than_the_bound_is_cut_one_past_it_so_the_sweep_can_refuse_it() {
    let rows: String = (0..MAX_SEEN + 100)
        .map(|n| row(&format!("s{n}"), 5, "sri-a-s---", "data", "", NO, ""))
        .collect();
    let bench = bench_with(&rows);
    assert_eq!(bench.runner().list().unwrap().len(), MAX_SEEN + 1);
}
