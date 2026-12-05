use super::*;

fn unit(name: &str, activating: u64, activated: u64, after: &[&str]) -> UnitTimes {
    UnitTimes {
        name: name.into(),
        activating,
        activated,
        deactivated: 0,
        after: after.iter().map(|a| (*a).to_owned()).collect(),
    }
}

const STAMPS: BootStamps = BootStamps {
    firmware: 9_000,
    loader: 4_000,
    initrd: 1_000,
    userspace: 3_000,
    finish: 10_000,
};

#[test]
fn each_stage_of_the_system_boot_is_told_and_the_total_counts_the_firmware() {
    let summary = summary(&STAMPS, false).unwrap();
    assert_eq!(
        summary.phases,
        [
            (Phase::Firmware, 5_000),
            (Phase::Loader, 4_000),
            (Phase::Kernel, 1_000),
            (Phase::Initrd, 2_000),
            (Phase::Userspace, 7_000),
        ]
    );
    assert_eq!(summary.total, 19_000);
}

#[test]
fn stages_that_are_not_there_are_left_out() {
    let stamps = BootStamps {
        userspace: 3_000,
        finish: 10_000,
        ..BootStamps::default()
    };
    let summary = summary(&stamps, false).unwrap();
    assert_eq!(
        summary.phases,
        [(Phase::Kernel, 3_000), (Phase::Userspace, 7_000)]
    );
    assert_eq!(summary.total, 10_000);
}

#[test]
fn the_users_manager_only_has_its_own_stage() {
    let summary = summary(&STAMPS, true).unwrap();
    assert_eq!(summary.phases, [(Phase::Userspace, 7_000)]);
    assert_eq!(summary.total, 7_000);
}

#[test]
fn a_boot_that_has_not_finished_has_no_summary() {
    let unfinished = BootStamps {
        finish: 0,
        ..STAMPS
    };
    assert_eq!(summary(&unfinished, false), None);
}

#[test]
fn blame_lists_what_took_time_slowest_first() {
    let mut once = unit("once.service", 100, 0, &[]);
    once.deactivated = 800;
    let units = [
        unit("quick.service", 100, 200, &[]),
        unit("slow.service", 100, 900, &[]),
        unit("never.service", 0, 0, &[]),
        unit("instant.target", 100, 100, &[]),
        once,
    ];
    assert_eq!(
        blame(&units),
        [
            ("slow.service".into(), 800),
            ("once.service".into(), 700),
            ("quick.service".into(), 100),
        ]
    );
}

#[test]
fn the_chain_follows_what_was_up_last() {
    let units = [
        unit(
            "graphical.target",
            9_000,
            9_000,
            &["a.service", "b.service"],
        ),
        unit("a.service", 4_000, 5_000, &[]),
        unit("b.service", 6_000, 8_000, &["basic.target"]),
        unit("basic.target", 3_500, 3_500, &["late.service"]),
        // Up after the boot ended: it held nothing up.
        unit("late.service", 11_000, 12_000, &[]),
    ];
    let chain = critical_chain(&units, &STAMPS, "graphical.target");
    assert_eq!(
        chain,
        [
            Link {
                name: "graphical.target".into(),
                at: 6_000,
                took: 0
            },
            Link {
                name: "b.service".into(),
                at: 3_000,
                took: 2_000
            },
            Link {
                name: "basic.target".into(),
                at: 500,
                took: 0
            },
        ]
    );
}

#[test]
fn a_loop_ends_the_chain_and_an_unknown_target_has_none() {
    let units = [
        unit("a.target", 4_000, 4_000, &["b.target"]),
        unit("b.target", 4_000, 4_000, &["a.target"]),
    ];
    assert_eq!(critical_chain(&units, &STAMPS, "a.target").len(), 2);
    assert!(critical_chain(&units, &STAMPS, "missing.target").is_empty());
}
