use std::time::Duration;

use crate::notice::Urgency;

use super::*;

const SECOND: Duration = Duration::from_secs(1);

fn notice(summary: &str, lasts: Option<Duration>, passing: bool) -> Notice {
    Notice {
        app: String::new(),
        summary: summary.to_owned(),
        body: String::new(),
        urgency: Urgency::Normal,
        lasts,
        level: None,
        passing,
        clickable: false,
    }
}

fn seen(store: &Store) -> Vec<&str> {
    store.visible().map(|(_, n)| n.summary.as_str()).collect()
}

#[test]
fn the_newest_are_seen_first_and_only_a_few() {
    let mut store = Store::default();
    let now = Instant::now();
    for id in 1..=6 {
        store.add(id, notice(&id.to_string(), None, false), now);
    }
    assert_eq!(seen(&store), ["6", "5", "4", "3"]);
    store.remove(6);
    assert_eq!(seen(&store), ["5", "4", "3", "2"]);
}

#[test]
fn the_same_id_takes_the_place_of_the_one_before() {
    let mut store = Store::default();
    let now = Instant::now();
    store.add(1, notice("a", None, false), now);
    store.add(2, notice("b", None, false), now);
    store.add(1, notice("c", None, false), now);
    assert_eq!(seen(&store), ["b", "c"]);
}

#[test]
fn the_oldest_make_room_when_too_many_come() {
    let mut store = Store::default();
    let now = Instant::now();
    for id in 0..32 {
        assert!(store.add(id, notice("x", None, false), now).is_empty());
    }
    assert_eq!(store.add(32, notice("x", None, false), now), [0]);
}

#[test]
fn what_is_due_goes_and_what_is_to_stay_stays() {
    let mut store = Store::default();
    let now = Instant::now();
    store.add(1, notice("short", Some(SECOND), false), now);
    store.add(2, notice("long", Some(SECOND * 5), false), now);
    store.add(3, notice("stays", None, false), now);
    store.add(4, notice("volume", Some(SECOND * 2), true), now);

    assert_eq!(store.next_deadline(), Some(now + SECOND));
    assert!(store.expire(now).is_empty());
    assert_eq!(store.expire(now + SECOND), [1]);
    assert_eq!(store.next_deadline(), Some(now + SECOND * 2));
    assert_eq!(store.expire(now + SECOND * 5), [2, 4]);
    assert_eq!(seen(&store), ["stays"]);
    assert!(store.passing().is_none());
    assert_eq!(store.next_deadline(), None);
}

#[test]
fn there_is_one_passing_notice_and_it_is_not_in_the_pile() {
    let mut store = Store::default();
    let now = Instant::now();
    store.add(1, notice("40 %", Some(SECOND), true), now);
    store.add(2, notice("45 %", Some(SECOND), true), now);
    assert!(seen(&store).is_empty());
    assert_eq!(store.passing().map(|n| n.summary.as_str()), Some("45 %"));
    assert!(!store.remove(1));
    assert!(store.remove(2));
    assert!(!store.remove(2));
}
