use sysdeck_ipp::SafeText;

use super::*;
use crate::fixtures::printer;

fn with(uuid: Option<&str>, time: Option<i32>) -> Printer {
    let mut printer = printer("hp");
    printer.uuid = uuid.map(|uuid| SafeText::new(uuid, 255));
    printer.state_change_time = time;
    printer
}

const ALL: [Change; 5] = [
    Change::Default,
    Change::Enable(true),
    Change::Enable(false),
    Change::Accept(false),
    Change::Remove,
];

#[test]
fn the_same_printer_is_the_pinned_one_for_every_change() {
    let pin = PrinterPin::of(&with(Some("urn:uuid:1"), Some(5)), 3);
    for change in ALL {
        assert!(pin.is(&with(Some("urn:uuid:1"), Some(5)), change));
    }
    assert_eq!(pin.queued, 3);
}

#[test]
fn a_printer_made_again_under_the_same_name_is_not_the_pinned_one() {
    let pin = PrinterPin::of(&with(Some("urn:uuid:1"), Some(5)), 0);
    for change in ALL {
        assert!(
            !pin.is(&with(Some("urn:uuid:2"), Some(5)), change),
            "{change:?}"
        );
        assert!(!pin.is(&with(None, Some(5)), change), "{change:?}");
    }
    let unnamed = PrinterPin::of(&with(None, Some(5)), 0);
    assert!(unnamed.is(&with(None, Some(5)), Change::Remove));
    assert!(!unnamed.is(&with(Some("urn:uuid:1"), Some(5)), Change::Remove));
}

#[test]
fn another_name_is_not_the_pinned_printer() {
    let pin = PrinterPin::of(&with(Some("urn:uuid:1"), Some(5)), 0);
    let mut other = with(Some("urn:uuid:1"), Some(5));
    other.name = PrinterName::new("other").unwrap();
    assert!(!pin.is(&other, Change::Default));
}

#[test]
fn a_state_that_moved_on_stops_every_change_but_the_default() {
    let pin = PrinterPin::of(&with(Some("urn:uuid:1"), Some(5)), 0);
    let later = with(Some("urn:uuid:1"), Some(6));
    assert!(pin.is(&later, Change::Default));
    for change in ALL.into_iter().filter(|c| *c != Change::Default) {
        assert!(!pin.is(&later, change), "{change:?}");
    }
    assert!(!pin.is(&with(Some("urn:uuid:1"), None), Change::Remove));
}
