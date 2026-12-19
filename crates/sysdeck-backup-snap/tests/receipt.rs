#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_snap::{Copied, Receipt};

#[test]
fn a_receipt_is_the_id_of_a_snapshot_and_nothing_else() {
    let id = "0123456789abcdef".repeat(4);
    let receipt = Receipt::new(&id).unwrap();
    assert_eq!(receipt.as_str(), id);
    assert_eq!(receipt.to_string(), id);
    for bad in [
        "",
        &id[..63],
        &format!("{id}0"),
        &id.to_uppercase(),
        &format!("{}g", &id[..63]),
        &format!("{} ", &id[..63]),
        &format!("{}\n", &id[..63]),
        &format!("{}\u{e9}", &id[..62]),
        &format!("/{}", &id[..63]),
        &format!("{}`", &id[..63]),
        &format!("{}@", &id[..63]),
    ] {
        assert!(Receipt::new(bad).is_err(), "{bad:?}");
    }
    assert_eq!(Copied::default(), Copied::Nothing);
}
