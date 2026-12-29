//! Each answer is for the action it was asked about: reading, or writing (finding A-04 of the
//! audit of 2026-12-29).

use super::{
    tests::{rig, said},
    *,
};

#[tokio::test(flavor = "multi_thread")]
async fn a_yes_to_reading_lets_nothing_be_written_without_asking() {
    // This time, and then always: neither is a yes to writing (or deleting).
    let rig = rig(
        "readonly",
        true,
        vec![
            said(Verdict::Once),
            said(Verdict::Always),
            said(Verdict::Always),
        ],
    );
    let tool = || "/usr/bin/secret-tool".to_owned();
    assert_eq!(rig.access.check(":1.1", Action::Read).await, Ok(()));
    // Writing after this time to read is a question of its own: the user says always.
    assert_eq!(rig.access.check(":1.1", Action::Write).await, Ok(()));
    // Another connection: always to write was kept, reading is asked again.
    assert_eq!(rig.access.check(":1.2", Action::Write).await, Ok(()));
    assert_eq!(rig.access.check(":1.2", Action::Read).await, Ok(()));
    assert_eq!(
        rig.user.asked(),
        [
            (tool(), Action::Read),
            (tool(), Action::Write),
            (tool(), Action::Read)
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn always_to_read_and_never_to_write_are_both_kept() {
    let rig = rig(
        "split",
        true,
        vec![said(Verdict::Always), said(Verdict::Never)],
    );
    assert_eq!(rig.access.check(":1.1", Action::Read).await, Ok(()));
    assert_eq!(
        rig.access.check(":1.1", Action::Write).await,
        Err(Refusal::Denied)
    );
    assert_eq!(rig.access.check(":1.2", Action::Read).await, Ok(()));
    assert_eq!(
        rig.access.check(":1.2", Action::Write).await,
        Err(Refusal::Denied)
    );
    assert_eq!(rig.user.asked().len(), 2, "nothing more is asked");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_yes_to_writing_is_not_a_yes_to_reading() {
    let rig = rig(
        "writeonly",
        true,
        vec![said(Verdict::Always), said(Verdict::Never)],
    );
    assert_eq!(rig.access.check(":1.1", Action::Write).await, Ok(()));
    assert_eq!(
        rig.access.check(":1.1", Action::Read).await,
        Err(Refusal::Denied)
    );
    assert_eq!(rig.user.asked().len(), 2);
}
