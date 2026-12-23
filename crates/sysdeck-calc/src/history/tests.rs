use super::*;

fn entry(n: usize) -> Entry {
    Entry {
        expression: format!("{n}+0"),
        shown: n.to_string(),
    }
}

#[test]
fn the_newest_is_first() {
    let mut history = History::default();
    assert!(history.is_empty());
    assert_eq!(history.back(0), None);
    history.push(entry(1));
    history.push(entry(2));
    assert_eq!(history.iter().count(), 2);
    assert_eq!(history.back(0), Some(&entry(2)));
    assert_eq!(history.back(1), Some(&entry(1)));
    assert_eq!(history.back(2), None);
    let order: Vec<_> = history.iter().map(|e| e.shown.as_str()).collect();
    assert_eq!(order, ["2", "1"]);
}

#[test]
fn the_oldest_goes_when_there_is_no_room() {
    let mut history = History::default();
    for n in 0..MAX_ENTRIES {
        history.push(entry(n));
    }
    assert_eq!(history.iter().count(), MAX_ENTRIES);
    assert_eq!(history.back(MAX_ENTRIES - 1), Some(&entry(0)));
    history.push(entry(MAX_ENTRIES));
    assert_eq!(history.iter().count(), MAX_ENTRIES);
    assert_eq!(history.back(0), Some(&entry(MAX_ENTRIES)));
    assert_eq!(history.back(MAX_ENTRIES - 1), Some(&entry(1)));
    assert_eq!(history.back(MAX_ENTRIES), None);
}
