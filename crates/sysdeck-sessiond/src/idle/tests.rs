use std::sync::mpsc::Receiver;
use std::time::Duration;

use sysdeck_core::session_power::Action;
use sysdeck_wayland::testing::idle_notify::{Script, Told, start};

use super::*;

/// The client side, and the waits the compositor was asked for. The compositor says "idle" at once
/// to whatever is asked of it, then that somebody is back.
fn compositor() -> (Idle, Receiver<Told>) {
    let (socket, told) = start(Script {
        idled: 1,
        resumed: 1,
    });
    let connection = Connection::from_socket(socket).unwrap();
    (Idle::over(connection).unwrap(), told)
}

/// The times of the waits that the compositor was asked for, in milliseconds.
fn asked(told: &Receiver<Told>) -> Vec<u32> {
    told.try_iter()
        .filter_map(|told| match told {
            Told::Asked(milliseconds) => Some(milliseconds),
            Told::Destroyed | Told::NotifierDestroyed => None,
        })
        .collect()
}

fn lock_after(minutes: u32) -> IdleStep {
    IdleStep {
        seconds: minutes * 60,
        then: IdleThen::Lock,
    }
}

async fn due(idle: &mut Idle) -> Heard {
    tokio::time::timeout(Duration::from_secs(5), idle.due())
        .await
        .expect("the compositor answers")
        .expect("the compositor is there")
}

#[tokio::test(flavor = "multi_thread")]
async fn each_step_is_asked_for_in_milliseconds_and_told_when_due() {
    let (mut idle, waits) = compositor();
    let suspend = IdleThen::Do(Action::Suspend);

    idle.follow(vec![
        lock_after(5),
        IdleStep {
            seconds: 30 * 60,
            then: suspend,
        },
    ])
    .unwrap();
    let told = [due(&mut idle).await, due(&mut idle).await];

    // Somebody coming back after these says nothing: only the dimming is undone by it.
    assert_eq!(told, [Heard::Due(IdleThen::Lock), Heard::Due(suspend)]);
    assert_eq!(asked(&waits), [300_000, 1_800_000]);
}

#[tokio::test(flavor = "multi_thread")]
async fn somebody_coming_back_is_told_only_after_a_dimming() {
    let (mut idle, waits) = compositor();

    idle.follow(vec![IdleStep {
        seconds: 30,
        then: IdleThen::Dim,
    }])
    .unwrap();
    let told = [due(&mut idle).await, due(&mut idle).await];

    assert_eq!(told, [Heard::Due(IdleThen::Dim), Heard::Active]);
    assert_eq!(asked(&waits), [30_000]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_plan_is_not_asked_for_again_and_a_new_one_is() {
    let (mut idle, waits) = compositor();

    idle.follow(vec![lock_after(5)]).unwrap();
    due(&mut idle).await;
    idle.follow(vec![lock_after(5)]).unwrap();
    idle.follow(vec![lock_after(1)]).unwrap();
    due(&mut idle).await;

    assert_eq!(asked(&waits), [300_000, 60_000]);
}
