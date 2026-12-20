//! The runner over a command layer that is told what to answer: which commands it makes, in which
//! order, and what it does with what comes back.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use sysdeck_backup_snap::{RunId, RunnerError, SnapshotName, ZfsName};
use sysdeck_backup_zfs::{
    Call, CommandRunner, ExecError, FakeExec, Output, SnapRef, Snapshot, ZfsRunner,
};

const SNAP: &str = "tank/home@sysdeck-bak-20270115T080000Z-00000000000000ab";
const AT: &str = "/run/sysdeck-backup/00000000000000ab";

fn dataset() -> ZfsName {
    ZfsName::new("tank/home").unwrap()
}

fn name() -> SnapshotName {
    SnapshotName::new(1_800_000_000, RunId::new(0xab)).unwrap()
}

fn snapshot() -> Snapshot {
    Snapshot::new(dataset(), name())
}

fn snap(guid: u64) -> SnapRef {
    SnapRef {
        snapshot: snapshot(),
        guid,
    }
}

fn listing(guid: u64) -> String {
    format!("tank/home@daily\t5\t-\n{SNAP}\t{guid}\t00000000000000ab\n")
}

fn held() -> Output {
    Output::ok(&format!("{SNAP}\tsysdeck-backup\t1800000000\n"))
}

fn done(runner: CommandRunner<FakeExec>) {
    let exec = runner.into_exec();
    assert!(exec.unexpected.is_empty(), "{:?}", exec.unexpected);
    assert_eq!(exec.left(), 0, "a command that was expected was not made");
}

#[test]
fn a_dataset_is_read_with_one_command() {
    let text =
        "type\tfilesystem\nguid\t9\navailable\t5000\ncanmount\ton\nencryption\toff\nkeystatus\t-\n";
    let exec = FakeExec::new().expect(Call::inspect(&dataset()), Ok(Output::ok(text)));
    let mut runner = CommandRunner::new(exec);
    assert_eq!(runner.inspect(&dataset()).unwrap().guid, 9);
    done(runner);
}

#[test]
fn what_cannot_be_read_or_did_not_work_is_a_failure_and_a_timeout_is_a_timeout() {
    for (answer, why) in [
        (Ok(Output::failed()), RunnerError::Failed),
        (Ok(Output::ok("nonsense")), RunnerError::Failed),
        (Err(ExecError::Spawn), RunnerError::Failed),
        (Err(ExecError::TooMuch), RunnerError::Failed),
        (Err(ExecError::TimedOut), RunnerError::TimedOut),
    ] {
        let exec = FakeExec::new().expect(Call::inspect(&dataset()), answer);
        assert_eq!(CommandRunner::new(exec).inspect(&dataset()), Err(why));
    }
}

#[test]
fn a_snapshot_is_made_marked_and_read_back_with_its_guid() {
    let exec = FakeExec::new()
        .expect(
            Call::create(&snapshot(), RunId::new(0xab)),
            Ok(Output::ok("")),
        )
        .expect(Call::ours(&dataset()), Ok(Output::ok(&listing(77))));
    let mut runner = CommandRunner::new(exec);
    assert_eq!(runner.create(&dataset(), &name()).unwrap(), snap(77));
    done(runner);
}

#[test]
fn a_snapshot_that_was_made_and_is_not_there_when_read_is_a_failure() {
    let exec = FakeExec::new()
        .expect(
            Call::create(&snapshot(), RunId::new(0xab)),
            Ok(Output::ok("")),
        )
        .expect(
            Call::ours(&dataset()),
            Ok(Output::ok("tank/home@daily\t5\t-\n")),
        );
    assert_eq!(
        CommandRunner::new(exec).create(&dataset(), &name()),
        Err(RunnerError::Failed)
    );
    let exec = FakeExec::new().expect(
        Call::create(&snapshot(), RunId::new(0xab)),
        Ok(Output::failed()),
    );
    let mut runner = CommandRunner::new(exec);
    assert_eq!(runner.create(&dataset(), &name()), Err(RunnerError::Failed));
    assert_eq!(
        runner.into_exec().seen.len(),
        1,
        "nothing is read if nothing was made"
    );
}

#[test]
fn a_snapshot_is_held_mounted_and_unmounted_with_the_commands_of_the_grammar() {
    let exec = FakeExec::new()
        .expect(Call::hold(&snapshot()), Ok(Output::ok("")))
        .expect(Call::ours(&dataset()), Ok(Output::ok(&listing(1))))
        .expect(
            Call::mount(&snapshot(), Path::new(AT)).unwrap(),
            Ok(Output::ok("")),
        )
        .expect(Call::unmount(Path::new(AT)).unwrap(), Ok(Output::ok("")))
        .expect(Call::hold(&snapshot()), Ok(Output::failed()));
    let mut runner = CommandRunner::new(exec);
    assert_eq!(runner.hold(&snap(1)), Ok(()));
    assert_eq!(runner.mount(&snap(1), Path::new(AT)), Ok(()));
    assert_eq!(runner.unmount(Path::new(AT)), Ok(()));
    assert_eq!(runner.hold(&snap(1)), Err(RunnerError::Failed));
    done(runner);
}

#[test]
fn a_snapshot_is_mounted_only_after_it_is_read_again_and_is_the_same() {
    let at = Path::new(AT);
    let exec = FakeExec::new().expect(Call::ours(&dataset()), Ok(Output::ok("")));
    let mut runner = CommandRunner::new(exec);
    assert_eq!(runner.mount(&snap(1), at), Err(RunnerError::Gone));
    assert_eq!(runner.into_exec().seen.len(), 1, "no mount was asked");
    let exec = FakeExec::new().expect(Call::ours(&dataset()), Ok(Output::ok(&listing(2))));
    let mut runner = CommandRunner::new(exec);
    assert_eq!(runner.mount(&snap(1), at), Err(RunnerError::Failed));
    assert_eq!(runner.into_exec().seen.len(), 1, "no mount was asked");
}

#[test]
fn a_mount_in_a_place_that_is_not_plain_makes_no_command_at_all() {
    let mut runner = CommandRunner::new(FakeExec::new());
    assert_eq!(
        runner.mount(&snap(1), Path::new("../x")),
        Err(RunnerError::Failed)
    );
    assert_eq!(runner.unmount(Path::new("x")), Err(RunnerError::Failed));
    assert!(runner.into_exec().seen.is_empty());
}

#[test]
fn a_hold_that_is_not_there_is_gone_and_one_that_cannot_be_released_is_a_failure() {
    let release = Call::release(&snapshot());
    let holds = Call::holds(&snapshot());
    let exec = FakeExec::new().expect(release.clone(), Ok(Output::ok("")));
    assert_eq!(CommandRunner::new(exec).release(&snap(1)), Ok(()));
    let exec = FakeExec::new()
        .expect(release.clone(), Ok(Output::failed()))
        .expect(holds.clone(), Ok(Output::ok("")));
    assert_eq!(
        CommandRunner::new(exec).release(&snap(1)),
        Err(RunnerError::Gone)
    );
    let exec = FakeExec::new()
        .expect(release.clone(), Ok(Output::failed()))
        .expect(holds.clone(), Ok(Output::failed()));
    assert_eq!(
        CommandRunner::new(exec).release(&snap(1)),
        Err(RunnerError::Gone),
        "the snapshot is gone"
    );
    let exec = FakeExec::new()
        .expect(release, Ok(Output::failed()))
        .expect(holds, Ok(held()));
    assert_eq!(
        CommandRunner::new(exec).release(&snap(1)),
        Err(RunnerError::Failed)
    );
}

#[test]
fn a_snapshot_is_destroyed_only_after_it_is_read_again_and_is_the_same() {
    let exec = FakeExec::new()
        .expect(Call::ours(&dataset()), Ok(Output::ok(&listing(77))))
        .expect(Call::destroy(&snapshot()), Ok(Output::ok("")));
    let mut runner = CommandRunner::new(exec);
    assert_eq!(runner.destroy(&snap(77)), Ok(()));
    done(runner);
}

#[test]
fn a_snapshot_that_is_not_there_is_gone_and_one_with_another_guid_is_not_touched() {
    let exec = FakeExec::new().expect(
        Call::ours(&dataset()),
        Ok(Output::ok("tank/home@daily\t5\t-\n")),
    );
    let mut runner = CommandRunner::new(exec);
    assert_eq!(runner.destroy(&snap(77)), Err(RunnerError::Gone));
    assert_eq!(runner.into_exec().seen.len(), 1, "no destroy was asked");
    let exec = FakeExec::new().expect(Call::ours(&dataset()), Ok(Output::ok(&listing(78))));
    let mut runner = CommandRunner::new(exec);
    assert_eq!(
        runner.destroy(&snap(77)),
        Err(RunnerError::Failed),
        "somebody made another with the same name"
    );
    assert_eq!(runner.into_exec().seen.len(), 1, "no destroy was asked");
}

#[test]
fn a_snapshot_that_is_held_is_busy_and_any_other_failure_is_a_failure() {
    let list = Call::ours(&dataset());
    let destroy = Call::destroy(&snapshot());
    let exec = FakeExec::new()
        .expect(list.clone(), Ok(Output::ok(&listing(77))))
        .expect(destroy.clone(), Ok(Output::failed()))
        .expect(Call::holds(&snapshot()), Ok(held()));
    assert_eq!(
        CommandRunner::new(exec).destroy(&snap(77)),
        Err(RunnerError::Busy)
    );
    let exec = FakeExec::new()
        .expect(list.clone(), Ok(Output::ok(&listing(77))))
        .expect(destroy.clone(), Ok(Output::failed()))
        .expect(Call::holds(&snapshot()), Ok(Output::ok("")));
    assert_eq!(
        CommandRunner::new(exec).destroy(&snap(77)),
        Err(RunnerError::Failed)
    );
    let exec = FakeExec::new()
        .expect(list, Ok(Output::ok(&listing(77))))
        .expect(destroy, Err(ExecError::TimedOut));
    assert_eq!(
        CommandRunner::new(exec).destroy(&snap(77)),
        Err(RunnerError::TimedOut)
    );
}

#[test]
fn the_snapshots_of_ours_are_listed_with_one_command_and_the_others_are_not_in_it() {
    let exec = FakeExec::new().expect(Call::ours(&dataset()), Ok(Output::ok(&listing(77))));
    let mut runner = CommandRunner::new(exec);
    assert_eq!(runner.ours(&dataset()).unwrap(), [snap(77)]);
    done(runner);
    let exec = FakeExec::new().expect(Call::ours(&dataset()), Ok(Output::ok("garbage")));
    assert_eq!(
        CommandRunner::new(exec).ours(&dataset()),
        Err(RunnerError::Failed)
    );
}
