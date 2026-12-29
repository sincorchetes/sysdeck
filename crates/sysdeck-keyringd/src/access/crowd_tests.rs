//! Locks, programs that come together, and the bound on what is remembered for this time.

use super::{
    tests::{PASSWORD, program, rig, said},
    *,
};

#[tokio::test(flavor = "multi_thread")]
async fn locking_forgets_this_time_and_keeps_always() {
    let rig = rig(
        "lock",
        true,
        vec![
            said(Verdict::Once),
            said(Verdict::Always),
            said(Verdict::Once),
        ],
    );
    rig.access.check(":1.1", Action::Read).await.unwrap();
    rig.access.check(":1.4", Action::Read).await.unwrap();
    rig.shared.lock();
    rig.user.passwords.lock().unwrap().push_back(Some(PASSWORD));
    rig.access.check(":1.4", Action::Read).await.unwrap();
    assert_eq!(rig.user.asked().len(), 2, "always was kept");
    rig.user.passwords.lock().unwrap().push_back(Some(PASSWORD));
    rig.shared.lock();
    rig.shared
        .with(|state, now| state.unlock(PASSWORD.as_bytes(), now))
        .unwrap();
    rig.access.check(":1.1", Action::Read).await.unwrap();
    assert_eq!(rig.user.asked().len(), 3, "this time was forgotten");
}

#[tokio::test(flavor = "multi_thread")]
async fn two_calls_of_one_program_at_once_ask_once() {
    let rig = rig("twice", true, vec![said(Verdict::Always)]);
    let (first, second) = tokio::join!(
        rig.access.check(":1.1", Action::Read),
        rig.access.check(":1.2", Action::Read)
    );
    assert_eq!((first, second), (Ok(()), Ok(())));
    assert_eq!(rig.user.asked().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_list_of_this_time_is_bounded() {
    let rig = rig("bound", true, vec![]);
    for n in 0..MOST_ONCE {
        rig.access
            .remember_this_time(&format!(":1.{n}"), program("/bin/x", "aa"), Action::Read);
    }
    assert_eq!(rig.access.once().programs.len(), MOST_ONCE);
    rig.access
        .remember_this_time(":2.1", program("/bin/y", "bb"), Action::Read);
    assert_eq!(rig.access.once().programs.len(), 1);
}
