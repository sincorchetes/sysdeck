use zeroize::Zeroizing;

use super::*;

fn text(value: &str) -> Content {
    Content::Text(Zeroizing::new(value.to_owned()))
}

fn image(size: usize) -> Content {
    Content::Image {
        mime: "image/png".into(),
        bytes: Zeroizing::new(vec![7; size]),
    }
}

fn labels(history: &History, most: usize) -> Vec<String> {
    history
        .list(most)
        .into_iter()
        .map(|row| row.label)
        .collect()
}

#[test]
fn the_newest_is_first_and_each_entry_has_an_id_that_stays() {
    let mut history = History::new(Limits::default());
    let one = history.offer(text("one")).unwrap();
    let two = history.offer(text("two")).unwrap();
    assert_ne!(one, two);
    assert_eq!(labels(&history, 10), ["two", "one"]);
    assert_eq!(history.get(one), Some(&text("one")));
    assert_eq!(history.get(99), None);
    assert_eq!(history.len(), 2);
    assert!(!history.is_empty());
}

#[test]
fn the_same_content_again_only_moves_to_the_top_and_keeps_its_id() {
    let mut history = History::new(Limits::default());
    let one = history.offer(text("one")).unwrap();
    history.offer(text("two"));
    assert_eq!(history.offer(text("one")), Some(one));
    assert_eq!(labels(&history, 10), ["one", "two"]);
    assert_eq!(history.len(), 2);
}

#[test]
fn only_the_asked_number_is_listed() {
    let mut history = History::new(Limits::default());
    for n in 0..15 {
        history.offer(text(&n.to_string()));
    }
    assert_eq!(history.list(10).len(), 10);
    assert_eq!(history.list(10)[0].label, "14");
    assert_eq!(history.list(0).len(), 0);
}

#[test]
fn past_the_number_of_entries_the_oldest_go() {
    let limits = Limits {
        entries: 3,
        ..Limits::default()
    };
    let mut history = History::new(limits);
    for n in 0..5 {
        history.offer(text(&n.to_string()));
    }
    assert_eq!(labels(&history, 10), ["4", "3", "2"]);
}

#[test]
fn one_entry_is_always_kept_even_with_a_limit_of_nothing() {
    let mut history = History::new(Limits {
        entries: 0,
        ..Limits::default()
    });
    history.offer(text("a"));
    history.offer(text("b"));
    assert_eq!(labels(&history, 10), ["b"]);
}

#[test]
fn a_text_or_an_image_over_its_limit_is_not_kept() {
    let limits = Limits {
        text_bytes: 4,
        image_bytes: 8,
        ..Limits::default()
    };
    let mut history = History::new(limits);
    assert!(history.offer(text("abcd")).is_some());
    assert!(history.offer(text("abcde")).is_none());
    assert!(history.offer(image(8)).is_some());
    assert!(history.offer(image(9)).is_none());
    assert_eq!(history.len(), 2);
}

#[test]
fn nothing_is_kept_of_nothing() {
    let mut history = History::new(Limits::default());
    assert!(history.offer(text("")).is_none());
    assert!(history.offer(image(0)).is_none());
    assert!(history.is_empty());
}

#[test]
fn with_images_off_they_are_not_kept_and_the_ones_there_go() {
    let mut history = History::new(Limits::default());
    history.offer(text("a"));
    history.offer(image(10));
    history.set_limits(Limits {
        images: false,
        ..Limits::default()
    });
    assert_eq!(labels(&history, 10), ["a"]);
    assert!(history.offer(image(10)).is_none());
}

#[test]
fn what_is_over_all_the_history_can_hold_pushes_the_oldest_out() {
    let limits = Limits {
        image_bytes: 40 * 1024 * 1024,
        ..Limits::default()
    };
    let mut history = History::new(limits);
    history.offer(text("old"));
    history.offer(image(33 * 1024 * 1024));
    let id = history.offer(image(33 * 1024 * 1024 + 1)).unwrap();
    assert!(!history.is_empty() && history.get(id).is_some());
    assert!(history.list(10).iter().all(|row| row.label != "old"));
    assert_eq!(TOTAL_BYTES, 64 * 1024 * 1024);
}

#[test]
fn while_paused_nothing_is_kept_and_what_there_is_stays() {
    let mut history = History::new(Limits::default());
    history.offer(text("a"));
    history.set_paused(true);
    assert!(history.is_paused());
    assert!(history.offer(text("b")).is_none());
    assert_eq!(labels(&history, 10), ["a"]);
    history.set_paused(false);
    assert!(!history.is_paused());
    assert!(history.offer(text("b")).is_some());
}

#[test]
fn an_entry_is_deleted_by_its_id_and_all_are_cleared() {
    let mut history = History::new(Limits::default());
    let a = history.offer(text("a")).unwrap();
    history.offer(text("b"));
    assert!(history.delete(a));
    assert!(!history.delete(a));
    assert_eq!(labels(&history, 10), ["b"]);
    history.clear();
    assert!(history.is_empty());
}

#[test]
fn lowering_the_limits_drops_what_no_longer_fits() {
    let mut history = History::new(Limits::default());
    history.offer(text("a"));
    history.offer(text("bbbbbb"));
    history.offer(text("c"));
    history.set_limits(Limits {
        text_bytes: 3,
        entries: 1,
        ..Limits::default()
    });
    assert_eq!(labels(&history, 10), ["c"]);
}

#[test]
fn an_image_is_listed_as_an_image_and_a_text_is_not() {
    let mut history = History::new(Limits::default());
    history.offer(text("a"));
    history.offer(image(10));
    let rows = history.list(10);
    assert!(rows[0].image && rows[0].label == "IMAGE");
    assert!(!rows[1].image);
}

#[test]
fn exactly_the_total_is_kept_and_one_byte_over_pushes_the_oldest_out() {
    let limits = Limits {
        image_bytes: 70 * 1024 * 1024,
        ..Limits::default()
    };
    let half = TOTAL_BYTES / 2;
    let mut history = History::new(limits);
    history.offer(image(half));
    history.offer(Content::Image {
        mime: "image/png".into(),
        bytes: Zeroizing::new(vec![9; half]),
    });
    assert_eq!(history.len(), 2, "exactly the total fits");
    history.offer(text("x"));
    assert_eq!(history.len(), 2, "one byte over: the oldest goes");
}

#[test]
fn one_entry_that_alone_passes_the_total_is_still_kept() {
    let limits = Limits {
        image_bytes: 70 * 1024 * 1024,
        ..Limits::default()
    };
    let mut history = History::new(limits);
    assert!(history.offer(image(TOTAL_BYTES + 1)).is_some());
    assert_eq!(history.len(), 1);
}

#[test]
fn what_is_exactly_at_a_new_limit_stays() {
    let mut history = History::new(Limits::default());
    history.offer(text("abc"));
    history.offer(image(8));
    history.set_limits(Limits {
        text_bytes: 3,
        image_bytes: 8,
        ..Limits::default()
    });
    assert_eq!(history.len(), 2);
    history.set_limits(Limits {
        text_bytes: 2,
        image_bytes: 7,
        ..Limits::default()
    });
    assert!(history.is_empty());
}
