use std::{sync::Arc, time::Duration};

use sysdeck_core::fan::{Fan, MIN_PERCENT};

use super::*;

/// A machine that records what it is asked, and has the temperature it is told.
struct Fake {
    hot: Mutex<Option<f64>>,
    calls: Mutex<Vec<(String, Control)>>,
    fails: bool,
}

impl Fake {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            hot: Mutex::new(Some(50.0)),
            calls: Mutex::new(vec![]),
            fails: false,
        })
    }
}

impl Hardware for Arc<Fake> {
    fn fans(&self) -> Vec<Fan> {
        vec![]
    }

    fn hottest(&self) -> Option<f64> {
        *self.hot.lock().unwrap()
    }

    fn apply(&self, fan: &str, control: Control) -> Result<(), String> {
        self.calls.lock().unwrap().push((fan.to_owned(), control));
        if self.fails {
            Err("boom".into())
        } else {
            Ok(())
        }
    }
}

fn calls(fake: &Fake) -> Vec<(String, Control)> {
    fake.calls.lock().unwrap().clone()
}

#[test]
fn a_hold_applies_the_speed_and_takes_a_lease() {
    let fake = Fake::new();
    let holds = Holds::new(fake.clone());
    holds.hold("a", 60, Instant::now()).unwrap();
    assert_eq!(calls(&fake), [("a".to_owned(), Control::Manual(60))]);
    assert_eq!(holds.held(), ["a"]);
}

#[test]
fn a_speed_out_of_range_or_a_hot_machine_refuses_before_anything_is_written() {
    let fake = Fake::new();
    let holds = Holds::new(fake.clone());
    assert_eq!(
        holds.hold("a", MIN_PERCENT - 1, Instant::now()),
        Err(HoldError::Refused(Refusal::OutOfRange))
    );
    assert_eq!(
        holds.hold("a", 101, Instant::now()),
        Err(HoldError::Refused(Refusal::OutOfRange))
    );
    *fake.hot.lock().unwrap() = Some(90.0);
    assert_eq!(
        holds.hold("a", 50, Instant::now()),
        Err(HoldError::Refused(Refusal::TooHot))
    );
    assert!(calls(&fake).is_empty() && holds.held().is_empty());
}

#[test]
fn a_lease_ends_by_itself_and_asking_again_renews_it() {
    let fake = Fake::new();
    let holds = Holds::new(fake.clone());
    let start = Instant::now();
    holds.hold("a", 50, start).unwrap();
    assert!(
        holds
            .expire(start + LEASE - Duration::from_secs(1))
            .is_empty()
    );
    holds
        .hold("a", 50, start + Duration::from_secs(60))
        .unwrap();
    assert!(
        holds
            .expire(start + LEASE + Duration::from_secs(1))
            .is_empty(),
        "renewed"
    );
    assert_eq!(holds.expire(start + Duration::from_secs(60) + LEASE), ["a"]);
    assert_eq!(
        calls(&fake).last().unwrap(),
        &("a".to_owned(), Control::Automatic)
    );
    assert!(holds.held().is_empty());
}

#[test]
fn when_the_machine_gets_hot_every_fan_held_is_given_back_at_once() {
    let fake = Fake::new();
    let holds = Holds::new(fake.clone());
    let now = Instant::now();
    holds.hold("a", 50, now).unwrap();
    holds.hold("b", 70, now).unwrap();
    *fake.hot.lock().unwrap() = Some(86.0);
    let mut given = holds.expire(now);
    given.sort();
    assert_eq!(given, ["a", "b"]);
    assert!(holds.held().is_empty());
}

#[test]
fn giving_a_fan_back_always_works_even_when_hot_and_even_for_one_that_was_not_held() {
    let fake = Fake::new();
    let holds = Holds::new(fake.clone());
    *fake.hot.lock().unwrap() = Some(120.0);
    holds.release("never-held").unwrap();
    assert_eq!(
        calls(&fake),
        [("never-held".to_owned(), Control::Automatic)]
    );
}

#[test]
fn stopping_gives_every_fan_back_and_a_failed_write_does_not_keep_a_lease() {
    let fake = Fake::new();
    let holds = Holds::new(fake.clone());
    holds.hold("a", 50, Instant::now()).unwrap();
    holds.hold("b", 50, Instant::now()).unwrap();
    holds.release_all();
    assert!(holds.held().is_empty());
    let broken = Arc::new(Fake {
        hot: Mutex::new(None),
        calls: Mutex::new(vec![]),
        fails: true,
    });
    let holds = Holds::new(broken);
    assert_eq!(
        holds.hold("a", 50, Instant::now()),
        Err(HoldError::Failed("boom".into()))
    );
    assert!(holds.held().is_empty());
}

#[test]
fn an_unknown_temperature_does_not_stop_a_hold() {
    let fake = Fake::new();
    *fake.hot.lock().unwrap() = None;
    assert!(Holds::new(fake).hold("a", 50, Instant::now()).is_ok());
}
