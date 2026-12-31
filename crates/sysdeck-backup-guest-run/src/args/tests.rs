#![allow(clippy::unwrap_used)]

use std::os::unix::ffi::OsStringExt;

use sysdeck_libvirt::sample_uuid;

use super::*;

fn words(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

#[test]
fn the_three_words_are_the_three_actions() {
    assert_eq!(parse(&words(&["serve"])), Ok(Action::Serve));
    assert_eq!(
        parse(&words(&["serve", "libvirt-asks-polkit"])),
        Ok(Action::ServeVouched)
    );
    assert_eq!(parse(&words(&["check"])), Ok(Action::Check));
    assert_eq!(
        parse(&words(&["check", "libvirt-asks-polkit"])),
        Ok(Action::CheckVouched)
    );
    assert_eq!(parse(&words(&["sweep"])), Ok(Action::Sweep));
    let uuid = sample_uuid(3);
    assert_eq!(
        parse(&words(&["pin", &uuid])),
        Ok(Action::Pin(DomainUuid::parse(&uuid).unwrap()))
    );
}

#[test]
fn everything_else_is_the_usage() {
    let uuid = sample_uuid(3);
    let cases: [Vec<&str>; 14] = [
        vec![],
        vec!["check", "now"],
        vec!["check", "libvirt-asks-polkit", "too"],
        vec!["serve", "now"],
        vec!["serve", "libvirt-asks-polkit", "too"],
        vec!["sweep", "libvirt-asks-polkit"],
        vec!["sweep", "--force"],
        vec!["pin"],
        vec!["pin", "not-a-uuid"],
        vec!["pin", &uuid, "extra"],
        vec!["Serve"],
        vec!["--help"],
        vec![""],
        vec!["pin", "00000000-0000-0000-0000-000000000000"],
    ];
    for case in cases {
        assert_eq!(parse(&words(&case)), Err(USAGE), "{case:?}");
    }
}

#[test]
fn an_argument_that_is_not_text_is_the_usage_and_no_panic() {
    let bad = vec![OsString::from_vec(vec![0xff, 0xfe])];
    assert_eq!(parse(&bad), Err(USAGE));
    let mixed = vec![OsString::from("pin"), OsString::from_vec(vec![0xc3])];
    assert_eq!(parse(&mixed), Err(USAGE));
}
