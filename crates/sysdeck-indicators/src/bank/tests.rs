use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use super::*;
use crate::{
    source::Fake,
    state::{Sound, Vpn, Wifi},
};

/// A fake that counts when it is dropped.
struct Counted {
    inner: Fake,
    dropped: Arc<AtomicUsize>,
}

impl Source for Counted {
    fn indicator(&self) -> Indicator {
        self.inner.indicator()
    }

    fn read(&mut self) -> Option<State> {
        self.inner.read()
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.dropped.fetch_add(1, Ordering::SeqCst);
    }
}

fn state_of(indicator: Indicator) -> Option<State> {
    match indicator {
        Indicator::Wifi => Some(State::Wifi(Wifi::Connected)),
        Indicator::Vpn => Some(State::Vpn(Vpn::Down)),
        Indicator::Sound => Some(State::Sound(Sound::Level(30))),
        _ => None,
    }
}

/// A bank, and how many sources it made and how many were dropped.
fn bank() -> (Bank, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let made = Arc::new(AtomicUsize::new(0));
    let dropped = Arc::new(AtomicUsize::new(0));
    let (made_by, dropped_by) = (made.clone(), dropped.clone());
    let make: Make = Box::new(move |indicator| {
        made_by.fetch_add(1, Ordering::SeqCst);
        Some(Box::new(Counted {
            inner: Fake::new(indicator, state_of(indicator)),
            dropped: dropped_by.clone(),
        }))
    });
    (Bank::new(make), made, dropped)
}

fn without(indicator: Indicator) -> BarIndicators {
    let mut choice = BarIndicators::default();
    choice.set(indicator, false);
    choice
}

#[test]
fn every_indicator_that_is_on_is_loaded_in_the_order_they_are_drawn() {
    let (mut bank, made, _) = bank();
    bank.follow(&BarIndicators::default());
    assert_eq!(bank.loaded(), Indicator::ALL);
    assert_eq!(made.load(Ordering::SeqCst), Indicator::ALL.len());
}

#[test]
fn one_that_is_off_is_never_made() {
    let (mut bank, made, _) = bank();
    bank.follow(&without(Indicator::Wifi));
    assert_eq!(made.load(Ordering::SeqCst), Indicator::ALL.len() - 1);
    assert!(!bank.loaded().contains(&Indicator::Wifi));
}

#[test]
fn turning_one_off_drops_it_and_on_again_makes_it_once_more_in_its_place() {
    let (mut bank, made, dropped) = bank();
    bank.follow(&BarIndicators::default());
    bank.follow(&without(Indicator::Vpn));
    assert_eq!(dropped.load(Ordering::SeqCst), 1);
    assert_eq!(bank.loaded().len(), Indicator::ALL.len() - 1);
    bank.follow(&BarIndicators::default());
    assert_eq!(made.load(Ordering::SeqCst), Indicator::ALL.len() + 1);
    assert_eq!(bank.loaded(), Indicator::ALL);
}

#[test]
fn following_the_same_choice_again_makes_and_drops_nothing() {
    let (mut bank, made, dropped) = bank();
    bank.follow(&BarIndicators::default());
    bank.follow(&BarIndicators::default());
    assert_eq!(made.load(Ordering::SeqCst), Indicator::ALL.len());
    assert_eq!(dropped.load(Ordering::SeqCst), 0);
}

#[test]
fn what_has_nothing_to_show_is_left_out_of_the_reading() {
    let (mut bank, _, _) = bank();
    bank.follow(&BarIndicators::default());
    assert_eq!(
        bank.read(),
        [
            State::Vpn(Vpn::Down),
            State::Wifi(Wifi::Connected),
            State::Sound(Sound::Level(30)),
        ]
    );
}

#[test]
fn an_indicator_with_no_source_yet_is_not_loaded() {
    let mut bank = Bank::new(Box::new(|indicator| {
        (indicator == Indicator::Sound).then(|| -> Box<dyn Source> {
            Box::new(Fake::new(indicator, Some(State::Sound(Sound::Muted))))
        })
    }));
    bank.follow(&BarIndicators::default());
    assert_eq!(bank.loaded(), [Indicator::Sound]);
    assert_eq!(bank.read(), [State::Sound(Sound::Muted)]);
}
