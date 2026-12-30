//! What a program may already do, for what an item says of itself (IMP-05): nobody is asked, and
//! nobody is told apart when no program could be let in.

use std::sync::atomic::{AtomicUsize, Ordering};

use futures_util::future::BoxFuture;

use super::{
    tests::{program, rig, said},
    *,
};
use crate::peer::Unknown;

/// The programs of the connections, counting how many times one was told apart.
#[derive(Default)]
struct Counted(AtomicUsize);

impl Peers for Counted {
    fn identify(&self, sender: &str) -> BoxFuture<'_, Result<Program, Unknown>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        let sender = sender.to_owned();
        Box::pin(async move {
            match sender.as_str() {
                ":1.1" | ":1.2" => Ok(program("/usr/bin/secret-tool", "aa")),
                ":1.4" => Ok(program("/usr/bin/git", "cc")),
                _ => Err(Unknown::Gone),
            }
        })
    }
}

/// An access over the keyring of `rig`, whose programs are counted.
fn counted(rig: &tests::Rig) -> (Access, Arc<Counted>) {
    let peers = Arc::new(Counted::default());
    let access = Access::new(rig.shared.clone(), rig.user.clone(), peers.clone());
    (access, peers)
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_told_apart_when_no_program_could_be_let_in() {
    let rig = rig("peek-none", true, vec![]);
    let (access, peers) = counted(&rig);
    assert!(!access.peek(":1.1", Action::Read).await);
    assert_eq!(peers.0.load(Ordering::SeqCst), 0);
    assert!(rig.user.asked().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn always_to_read_shows_to_that_program_only() {
    let rig = rig("peek-always", true, vec![said(Verdict::Always)]);
    let (access, _) = counted(&rig);
    access.check(":1.1", Action::Read).await.unwrap();
    assert!(
        access.peek(":1.2", Action::Read).await,
        "another connection of it"
    );
    assert!(!access.peek(":1.4", Action::Read).await, "another program");
    assert!(
        !access.peek(":9.9", Action::Read).await,
        "one that cannot be told"
    );
    assert!(
        !access.peek(":1.1", Action::Write).await,
        "reading is not writing"
    );
    assert_eq!(rig.user.asked().len(), 1, "a peek never asks");
}

#[tokio::test(flavor = "multi_thread")]
async fn this_time_shows_to_that_connection_only() {
    let rig = rig("peek-once", true, vec![said(Verdict::Once)]);
    let (access, peers) = counted(&rig);
    access.check(":1.1", Action::Read).await.unwrap();
    assert!(access.peek(":1.1", Action::Read).await);
    let before = peers.0.load(Ordering::SeqCst);
    assert!(!access.peek(":1.2", Action::Read).await);
    assert_eq!(
        peers.0.load(Ordering::SeqCst),
        before,
        "nothing said could be for :1.2"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_yes_to_writing_shows_nothing_to_read() {
    let rig = rig("peek-write", true, vec![said(Verdict::Always)]);
    let (access, _) = counted(&rig);
    access.check(":1.1", Action::Write).await.unwrap();
    assert!(!access.peek(":1.1", Action::Read).await);
    assert!(access.peek(":1.1", Action::Write).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_locked_keyring_shows_nothing_and_is_not_opened() {
    let rig = rig("peek-locked", true, vec![said(Verdict::Always)]);
    let (access, _) = counted(&rig);
    access.check(":1.1", Action::Read).await.unwrap();
    rig.shared.lock();
    assert!(!access.peek(":1.1", Action::Read).await);
    assert!(!rig.shared.with(|state, _| state.is_unlocked()));
}

#[tokio::test(flavor = "multi_thread")]
async fn past_the_programs_told_apart_at_once_the_answer_is_no() {
    let rig = rig("peek-turns", true, vec![said(Verdict::Always)]);
    let (access, _) = counted(&rig);
    access.check(":1.1", Action::Read).await.unwrap();
    let taken = access
        .peeking
        .try_acquire_many(u32::try_from(peek::MOST_AT_ONCE).unwrap())
        .unwrap();
    assert!(!access.peek(":1.1", Action::Read).await);
    drop(taken);
    assert!(access.peek(":1.1", Action::Read).await);
}
