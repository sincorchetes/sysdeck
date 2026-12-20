#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_schedule::{Ran, end_of_run};

#[test]
fn the_last_line_of_a_run_says_if_it_ended_well() {
    let id = "ab".repeat(32);
    assert_eq!(
        end_of_run(&format!("END state=done copied=1 snapshot={id}")),
        Some(Ran::Done)
    );
    assert_eq!(end_of_run("END state=done copied=0"), Some(Ran::Done));
    assert_eq!(end_of_run("END state=aborted copied=0"), Some(Ran::Failed));
    assert_eq!(end_of_run("END state=dirty copied=0"), Some(Ran::Failed));
}

#[test]
fn anything_else_is_not_the_end_of_a_run() {
    for line in [
        "",
        "END",
        "END state=",
        "END state=finished copied=0",
        "OK run=00000000000000ab",
        "end state=done",
        "ERR failed",
    ] {
        assert_eq!(end_of_run(line), None, "{line:?}");
    }
}
