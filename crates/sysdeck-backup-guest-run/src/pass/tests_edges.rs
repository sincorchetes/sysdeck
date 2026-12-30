#![allow(clippy::unwrap_used)]

//! The edges of a pass: the window, nothing to freeze, refusals, folders that cannot be written, and the
//! record kept between runs of other volumes.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::Mutex;

use sysdeck_backup_guest::{DiskPin, Skipped};
use sysdeck_libvirt::{FakeHypervisor, World};
use sysdeck_machine_spec::Connection;
use sysdeck_machine_xml::guest_disks;

use super::tests::*;
use super::*;
use crate::{fake::FakeHost, host::Dev};

#[test]
fn the_window_to_freeze_is_fifteen_seconds_from_the_first_and_exact() {
    for (cost, second_is_frozen) in [(14_999, true), (15_000, false), (1, true)] {
        let rig = rig(3);
        *rig.libvirt.freeze_cost.lock().unwrap() = cost;
        let pass = begin(&rig, all(3, CONTINUE)).unwrap();
        assert_eq!(
            rig.libvirt.calls().contains(&"freeze 1".to_owned()),
            second_is_frozen,
            "{cost}"
        );
        if !second_is_frozen {
            assert_eq!(outcome(&pass, 1), Outcome::CrashConsistent(Why::TimedOut));
            assert_eq!(outcome(&pass, 2), Outcome::CrashConsistent(Why::TimedOut));
            assert_eq!(pass.verdict(), &Verdict::Ready { frozen: 1 });
        }
    }
    // Two machines that take 14 999 ms each: the second starts inside the window, the third does not.
    let rig = rig(3);
    *rig.libvirt.freeze_cost.lock().unwrap() = 14_999;
    let pass = begin(&rig, all(3, CONTINUE)).unwrap();
    assert_eq!(rig.libvirt.calls(), ["freeze 0", "freeze 1"]);
    assert_eq!(outcome(&pass, 2), Outcome::CrashConsistent(Why::TimedOut));
    assert_eq!(pass.verdict(), &Verdict::Ready { frozen: 2 });
}

#[test]
fn a_machine_left_out_by_the_window_stops_the_run_if_its_policy_is_to_stop() {
    let rig = rig(2);
    *rig.libvirt.freeze_cost.lock().unwrap() = 15_000;
    let wanted = vec![wanted(0, CONTINUE), wanted(1, ABORT)];
    let pass = begin(&rig, wanted).unwrap();
    assert_eq!(
        pass.verdict(),
        &Verdict::Abort(vec![(uuid(1), Why::TimedOut)])
    );
    // What had been frozen is thawed, and nothing is left held.
    assert_eq!(rig.libvirt.calls(), ["freeze 0", "thaw 0"]);
    assert!(frozen_now(&rig).is_empty());
    assert_eq!(journal(&rig), None);
}

#[test]
fn when_nothing_is_to_be_frozen_the_pass_is_over_at_once_and_says_so_in_the_record() {
    let rig = rig(2);
    let mut world = World::sample(2);
    for domain in &mut world.domains {
        domain.raw.state = 5;
    }
    rig.libvirt.inner.set_world(world);
    let pass = begin(&rig, all(2, CONTINUE)).unwrap();
    assert_eq!(pass.verdict(), &Verdict::Nothing);
    assert!(!pass.is_open());
    assert_eq!(pass.deadline(), None);
    assert_eq!(rig.libvirt.calls(), Vec::<String>::new());
    assert_eq!(
        record(&rig)
            .machines
            .iter()
            .map(|(_, o, _)| *o)
            .collect::<Vec<_>>(),
        [Outcome::Skipped(Skipped::NotRunning); 2]
    );
    assert!(lock_is_free(&rig));
}

#[test]
fn a_run_that_another_process_holds_and_a_libvirt_that_cannot_say_are_refused_and_leave_nothing() {
    let rig = rig(1);
    let dir = StateDir::open(rig.runtime.path()).unwrap();
    let held = Journal::new(&dir, RunId::new(RUN)).hold().unwrap();
    assert_eq!(begin(&rig, all(1, CONTINUE)).err(), Some(Refused::Busy));
    assert_eq!(rig.libvirt.calls(), Vec::<String>::new());
    drop(held);
    // The refusal released what it had taken: the next one can begin.
    assert!(begin(&rig, all(1, CONTINUE)).is_ok());

    let down = rig;
    let absent = Scripted {
        inner: FakeHypervisor::absent(Connection::System, sysdeck_libvirt::Unavailable::NotRunning),
        clock: down.clock.clone(),
        journal: down.runtime.path().join("none"),
        freeze_cost: Mutex::new(0),
        thaw_cost: Mutex::new(0),
        freeze_errors: Mutex::default(),
        thaw_errors: Mutex::default(),
        log: Mutex::default(),
        journal_at_freeze: Mutex::default(),
    };
    let refused = Pass::begin(
        &absent,
        &down.host,
        &*down.clock,
        Request {
            run: RunId::new(RUN + 1),
            volume: volume(),
            wanted: all(1, CONTINUE),
            runtime: &down.runtime_dir,
            state: &down.state_dir,
        },
    );
    assert!(matches!(refused.err(), Some(Refused::Unavailable(_))));
    assert!(
        !down
            .runtime_dir
            .is_locked(&format!("{:016x}.lock", RUN + 1))
            .unwrap()
    );
}

#[test]
fn a_journal_that_cannot_be_written_stops_the_pass_with_nothing_frozen_whatever_the_policy() {
    // Root writes anywhere, so there is nothing to refuse it with.
    if rustix::process::geteuid().as_raw() == 0 {
        return;
    }
    for policy in [CONTINUE, ABORT] {
        let rig = rig(2);
        // The lock files are there already, so that the locks can be taken in a folder that cannot
        // be written.
        fs::write(rig.runtime.path().join(format!("{:016x}.lock", RUN)), "").unwrap();
        fs::write(rig.runtime.path().join(crate::pass::GUESTS), "").unwrap();
        fs::set_permissions(rig.runtime.path(), fs::Permissions::from_mode(0o500)).unwrap();
        let pass = begin(&rig, all(2, policy)).unwrap();
        assert_eq!(
            pass.verdict(),
            &Verdict::Abort(vec![(uuid(0), Why::Failed)])
        );
        assert_eq!(rig.libvirt.calls(), Vec::<String>::new());
        assert_eq!(outcome(&pass, 0), Outcome::Aborted(Why::Failed));
        assert_eq!(outcome(&pass, 1), UNTOUCHED);
        assert!(frozen_now(&rig).is_empty());
        fs::set_permissions(rig.runtime.path(), fs::Permissions::from_mode(0o700)).unwrap();
    }
}

#[test]
fn a_record_that_cannot_be_written_does_not_fail_the_pass() {
    if rustix::process::geteuid().as_raw() == 0 {
        return;
    }
    let rig = rig(1);
    fs::set_permissions(rig.state.path(), fs::Permissions::from_mode(0o500)).unwrap();
    let mut pass = begin(&rig, all(1, CONTINUE)).unwrap();
    assert_eq!(pass.verdict(), &Verdict::Ready { frozen: 1 });
    pass.finish(Ended::Thawed);
    assert!(pass.record_failed());
    assert!(frozen_now(&rig).is_empty());
    fs::set_permissions(rig.state.path(), fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn what_a_run_of_another_volume_did_not_touch_keeps_the_word_it_had() {
    let rig = rig(2);
    // Before, a pass told something of both. Now the second machine has its disk somewhere else.
    let before = format!("{} crash_agent_unavailable 5\n", uuid(1));
    fs::write(rig.state.path().join("last"), before).unwrap();
    let host = FakeHost::new()
        .mounts(TABLE)
        .block("/dev/vg0/vms", LV)
        .file("/var/lib/libvirt/images/m0.qcow2", LV)
        .file("/var/lib/libvirt/images/m1.qcow2", Dev::new(8, 2));
    let state = StateDir::open(rig.state.path()).unwrap();
    let runtime = StateDir::open(rig.runtime.path()).unwrap();
    let mut pass = Pass::begin(
        &rig.libvirt,
        &host,
        &*rig.clock,
        Request {
            run: RunId::new(RUN),
            volume: volume(),
            wanted: all(2, CONTINUE),
            runtime: &runtime,
            state: &state,
        },
    )
    .unwrap();
    pass.finish(Ended::Thawed);
    assert_eq!(
        record(&rig).machines,
        [
            (uuid(0), Outcome::Frozen { partial: false }, 1_000_000),
            (uuid(1), Outcome::CrashConsistent(Why::AgentUnavailable), 5)
        ]
    );
}

#[test]
fn a_plan_that_stops_the_run_freezes_nothing_and_says_why() {
    let rig = rig(2);
    let mut world = World::sample(2);
    for (index, domain) in world.domains.iter_mut().enumerate() {
        domain.raw.state = 1;
        // The first has a second disk that is not on the volume: partly on the run, and not accepted.
        let extra = if index == 0 {
            "<disk type='network' device='disk'><source protocol='nbd'/></disk>"
        } else {
            ""
        };
        let devices = format!("{}{extra}", disk_of(index));
        domain.xml_inactive = domain_xml(&devices);
        domain.xml_live = domain_xml(&devices);
    }
    rig.libvirt.inner.set_world(world);
    let mut machines = all(2, CONTINUE);
    machines[0].pin = DiskPin::of(
        &guest_disks(&domain_xml(&format!(
            "{}<disk type='network' device='disk'><source protocol='nbd'/></disk>",
            disk_of(0)
        )))
        .unwrap(),
    );
    let pass = begin(&rig, machines).unwrap();
    assert_eq!(
        pass.verdict(),
        &Verdict::Abort(vec![(uuid(0), Why::Partial)])
    );
    assert_eq!(rig.libvirt.calls(), Vec::<String>::new());
    assert_eq!(record(&rig).machines[0].1, Outcome::Aborted(Why::Partial));
    assert_eq!(pass.outcomes()[1].1, UNTOUCHED);
    assert!(lock_is_free(&rig));
}

#[test]
fn a_second_run_does_not_freeze_while_a_pass_of_another_run_is_open() {
    let rig = rig(1);
    let dir = StateDir::open(rig.runtime.path()).unwrap();
    // Another run, of another id, has its pass open on the machine.
    let other = dir.lock(crate::pass::GUESTS).unwrap();
    assert_eq!(begin(&rig, all(1, CONTINUE)).err(), Some(Refused::Busy));
    assert_eq!(
        rig.libvirt.calls(),
        Vec::<String>::new(),
        "nothing frozen, nothing thawed"
    );
    assert!(
        !dir.is_locked(&format!("{:016x}.lock", RUN)).unwrap(),
        "its own lock was not kept"
    );
    drop(other);
    let mut pass = begin(&rig, all(1, CONTINUE)).unwrap();
    assert!(
        dir.is_locked(crate::pass::GUESTS).unwrap(),
        "held while the pass is open"
    );
    pass.close();
    assert!(
        !dir.is_locked(crate::pass::GUESTS).unwrap(),
        "and let go when it closes"
    );
}
