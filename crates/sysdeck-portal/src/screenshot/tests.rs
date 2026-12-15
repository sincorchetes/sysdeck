#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use super::*;

#[test]
fn a_file_is_answered_with_its_address_and_nothing_else_with_none() {
    let (code, results) = answer(Shot::File(PathBuf::from("/home/u/a b.png")));
    assert_eq!(code, DONE);
    let uri = results
        .get("uri")
        .and_then(|v| String::try_from(v.clone()).ok());
    assert_eq!(uri.as_deref(), Some("file:///home/u/a%20b.png"));

    let (code, results) = answer(Shot::Cancelled);
    assert_eq!((code, results.len()), (CANCELLED, 0));
    let (code, results) = answer(Shot::Failed);
    assert_eq!((code, results.len()), (OTHER, 0));
}

#[test]
fn picking_a_color_is_told_to_be_something_else() {
    let screenshot = Screenshot {
        sharer: Arc::new(crate::sharer::Unavailable),
    };
    let path = ObjectPath::try_from("/org/freedesktop/portal/desktop/request/x/y").unwrap();
    let (code, results) = screenshot.pick_color(path, "app", "", HashMap::new());
    assert_eq!((code, results.len()), (OTHER, 0));
    assert_eq!(screenshot.version(), 2);
}
