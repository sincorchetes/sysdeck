use std::ffi::OsString;

use super::*;

fn name(n: usize) -> io::Result<Found> {
    Ok(Found {
        name: OsString::from(format!("n{n}")),
        kind: Kind::File,
    })
}

fn broken() -> io::Result<Found> {
    Err(io::Error::from(io::ErrorKind::PermissionDenied))
}

#[test]
fn names_are_collected_up_to_the_limit_and_one_more_says_there_is_more() {
    let names = || (0..5).map(name);
    let all = collect(names(), 5);
    assert_eq!((all.found.len(), all.cut, all.unreadable), (5, false, 0));
    let more = collect(names(), 4);
    assert_eq!((more.found.len(), more.cut), (4, true));
    let none = collect(names(), 0);
    assert_eq!((none.found.len(), none.cut), (0, true));
    let empty = collect(std::iter::empty(), 0);
    assert_eq!((empty.found.len(), empty.cut), (0, false));
}

#[test]
fn the_names_that_could_not_be_given_are_counted_and_are_not_names() {
    let items = vec![name(0), broken(), name(1), broken(), broken(), name(2)];
    let listing = collect(items.into_iter(), 10);
    assert_eq!(listing.found.len(), 3);
    assert_eq!(listing.unreadable, 3);
    assert!(!listing.cut);
}

#[test]
fn a_broken_name_does_not_take_a_place_of_the_limit() {
    let items = vec![broken(), name(0), broken(), name(1), name(2)];
    let listing = collect(items.into_iter(), 2);
    assert_eq!(listing.found.len(), 2);
    assert!(listing.cut);
    assert_eq!(listing.unreadable, 2);
}

#[test]
fn it_stops_reading_where_it_has_enough() {
    let mut read = 0;
    let names = (0..1_000_000).map(|n| {
        read += 1;
        name(n)
    });
    let listing = collect(names, 3);
    assert!(listing.cut);
    assert_eq!(read, 4);
}
