#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::origin;
use sysdeck_backup_snap::*;

const MIB: u64 = 1 << 20;

#[test]
fn a_classic_snapshot_is_10_percent_with_a_floor_of_2_gib_and_never_more_than_the_origin() {
    let limits = Limits::default();
    assert_eq!(limits.classic_size(100 * GIB), 10 * GIB);
    assert_eq!(limits.classic_size(20 * GIB), 2 * GIB);
    assert_eq!(limits.classic_size(10 * GIB), 2 * GIB);
    assert_eq!(limits.classic_size(GIB), GIB);
    assert_eq!(limits.classic_size(320 * MIB), 320 * MIB);
    assert_eq!(limits.classic_size(0), 0);
}

#[test]
fn a_classic_snapshot_needs_the_free_space_of_the_group_and_not_a_byte_less() {
    let limits = Limits::default();
    let mut found = origin(Layer::Classic);
    found.bytes = 100 * GIB;
    found.vg_free = 10 * GIB;
    assert_eq!(limits.admit(&found), Ok(Some(10 * GIB)));
    found.vg_free = 10 * GIB - 1;
    assert_eq!(limits.admit(&found), Err(Refusal::NoRoom));
}

#[test]
fn a_thin_snapshot_is_refused_when_the_pool_is_over_the_line_and_not_at_it() {
    let limits = Limits::default();
    let pool = |data, meta| PoolUse {
        data: Tenths::percent(data),
        meta: Tenths::percent(meta),
    };
    let mut found = origin(Layer::Thin);
    found.pool = Some(pool(80, 70));
    assert_eq!(limits.admit(&found), Ok(None));
    found.pool = Some(PoolUse {
        data: Tenths::new(801).unwrap(),
        meta: Tenths::percent(70),
    });
    assert_eq!(limits.admit(&found), Err(Refusal::PoolData));
    found.pool = Some(PoolUse {
        data: Tenths::percent(80),
        meta: Tenths::new(701).unwrap(),
    });
    assert_eq!(limits.admit(&found), Err(Refusal::PoolMeta));
    found.pool = None;
    assert_eq!(limits.admit(&found), Err(Refusal::PoolUnknown));
}

#[test]
fn the_levels_warn_and_abort_at_their_own_numbers_for_each_reading() {
    let limits = Limits::default();
    let classic = |t| Usage::Classic {
        used: Tenths::new(t).unwrap(),
        invalid: false,
    };
    assert_eq!(limits.judge(&classic(749)), Verdict::Fine);
    assert_eq!(limits.judge(&classic(750)), Verdict::Warn(Space::Classic));
    assert_eq!(limits.judge(&classic(899)), Verdict::Warn(Space::Classic));
    assert_eq!(limits.judge(&classic(900)), Verdict::Abort(Space::Classic));
    let thin = |data, meta| {
        Usage::Thin(PoolUse {
            data: Tenths::new(data).unwrap(),
            meta: Tenths::new(meta).unwrap(),
        })
    };
    assert_eq!(limits.judge(&thin(849, 799)), Verdict::Fine);
    assert_eq!(limits.judge(&thin(850, 0)), Verdict::Warn(Space::ThinData));
    assert_eq!(limits.judge(&thin(0, 800)), Verdict::Warn(Space::ThinMeta));
    assert_eq!(limits.judge(&thin(919, 0)), Verdict::Warn(Space::ThinData));
    assert_eq!(limits.judge(&thin(920, 0)), Verdict::Abort(Space::ThinData));
    assert_eq!(limits.judge(&thin(0, 879)), Verdict::Warn(Space::ThinMeta));
    assert_eq!(limits.judge(&thin(0, 880)), Verdict::Abort(Space::ThinMeta));
    // Metadata full while data is fine, and an abort wins over a warning.
    assert_eq!(
        limits.judge(&thin(860, 890)),
        Verdict::Abort(Space::ThinMeta)
    );
    assert_eq!(
        limits.judge(&thin(930, 810)),
        Verdict::Abort(Space::ThinData)
    );
}

#[test]
fn a_snapshot_that_lvm_dropped_is_an_abort_whatever_its_use_says() {
    let dropped = Usage::Classic {
        used: Tenths::percent(1),
        invalid: true,
    };
    assert_eq!(
        Limits::default().judge(&dropped),
        Verdict::Abort(Space::Invalid)
    );
}

#[test]
fn a_level_is_between_0_and_100_percent() {
    assert!(Tenths::new(1000).is_some());
    assert!(Tenths::new(1001).is_none());
    assert_eq!(Tenths::percent(100), Tenths::new(1000).unwrap());
    assert_eq!(Tenths::percent(500), Tenths::new(1000).unwrap());
    assert_eq!(Tenths::percent(u16::MAX), Tenths::new(1000).unwrap());
    assert!(Tenths::percent(7) < Tenths::percent(8));
}

#[test]
fn a_classic_snapshot_is_a_whole_number_of_sectors() {
    let limits = Limits {
        classic_floor: 8 * MIB,
        ..Limits::default()
    };
    // 10% of 320 MiB is 33554430 bytes, which `lvcreate` refuses: it is 33554432.
    assert_eq!(limits.classic_size(335_544_320), 33_554_432);
    for origin in [335_544_320, 100 * GIB + 512, 7 * GIB, 96 * MIB] {
        let size = limits.classic_size(origin);
        assert_eq!(size % 512, 0, "{origin}");
        assert!(size <= origin);
    }
    let limits = Limits {
        classic_floor: 8 * MIB + 1,
        ..limits
    };
    assert_eq!(
        limits.classic_size(40 * MIB),
        8 * MIB + 512,
        "a floor that is not a sector is rounded up"
    );
}

#[test]
fn a_level_reads_back_in_tenths() {
    assert_eq!(Tenths::new(454).unwrap().get(), 454);
    assert_eq!(Tenths::percent(7).get(), 70);
    assert_eq!(Tenths::percent(100).get(), 1000);
    assert_eq!(Tenths::new(0).unwrap().get(), 0);
}
