use std::os::unix::fs::symlink;

use zbus::{fdo, message::Message, names::OwnedErrorName};

use super::*;
use crate::scratch::Scratch;

fn peer(address: &str) -> Peer {
    Peer {
        address: address.into(),
        name: "phone".into(),
    }
}

const GOOD: &str = "AA:BB:CC:DD:EE:01";

#[test]
fn a_regular_file_with_a_full_path_and_a_good_address_is_fine() {
    let scratch = Scratch::new();
    let file = scratch.file("a.txt", "x");
    assert_eq!(check(&peer(GOOD), &[file]), Ok(()));
}

#[test]
fn everything_is_checked_again_before_it_is_sent() {
    let scratch = Scratch::new();
    let file = scratch.file("a.txt", "x");
    std::fs::create_dir(scratch.path("dir")).unwrap();
    symlink(&file, scratch.path("link")).unwrap();
    let bad_peer = check(&peer("AA:BB"), std::slice::from_ref(&file));
    assert!(bad_peer.is_err());
    assert!(check(&peer(GOOD), &[]).is_err());
    assert!(check(&peer(GOOD), &vec![file.clone(); MAX_FILES + 1]).is_err());
    assert!(check(&peer(GOOD), &[PathBuf::from("a.txt")]).is_err());
    assert!(check(&peer(GOOD), &[scratch.path("dir")]).is_err());
    assert!(check(&peer(GOOD), &[scratch.path("link")]).is_err());
    assert!(check(&peer(GOOD), &[scratch.path("missing")]).is_err());
}

fn method_error(name: &str, message: Option<&str>) -> zbus::Error {
    let reply = Message::method_call("/", "Anything").build(&()).unwrap();
    zbus::Error::MethodError(
        OwnedErrorName::try_from(name).unwrap(),
        message.map(str::to_owned),
        reply,
    )
}

#[test]
fn a_missing_service_is_told_by_which_one_it_was() {
    let gone = || zbus::Error::FDO(Box::new(fdo::Error::ServiceUnknown("x".into())));
    assert_eq!(trouble(&gone(), Service::Obex), Trouble::NoObex);
    assert_eq!(trouble(&gone(), Service::Bluez), Trouble::NoBluetooth);
    let owner = zbus::Error::FDO(Box::new(fdo::Error::NameHasNoOwner("x".into())));
    assert_eq!(trouble(&owner, Service::Obex), Trouble::NoObex);
}

#[test]
fn a_reason_from_the_service_is_what_the_user_reads_or_else_the_name_of_the_error() {
    let with = method_error("org.bluez.obex.Error.Failed", Some("Device unreachable"));
    assert_eq!(
        trouble(&with, Service::Obex),
        Trouble::Other("Device unreachable".into())
    );
    let without = method_error("org.bluez.obex.Error.NotAuthorized", None);
    assert_eq!(
        trouble(&without, Service::Obex),
        Trouble::Other("NotAuthorized".into())
    );
}

#[test]
fn a_missing_service_that_comes_as_a_plain_answer_of_the_bus_is_told_the_same() {
    let unknown = method_error(
        "org.freedesktop.DBus.Error.ServiceUnknown",
        Some("Unable to find it"),
    );
    assert_eq!(trouble(&unknown, Service::Obex), Trouble::NoObex);
    assert_eq!(trouble(&unknown, Service::Bluez), Trouble::NoBluetooth);
}

#[test]
fn a_portal_that_is_not_there_is_told_as_such() {
    let gone = zbus::Error::FDO(Box::new(fdo::Error::ServiceUnknown("x".into())));
    assert_eq!(trouble(&gone, Service::Portal), Trouble::NoPortal);
}

fn message() -> Mail {
    Mail {
        to: vec!["ana@example.com".into()],
        cc: vec!["bob@example.org".into()],
        bcc: vec![],
        subject: "Pictures".into(),
        body: "Hello".into(),
    }
}

#[test]
fn a_message_with_good_addresses_and_text_is_fine() {
    assert_eq!(check_mail(&message()), Ok(()));
}

#[test]
fn every_list_every_address_and_every_text_of_the_message_is_checked() {
    let with = |change: fn(&mut Mail)| {
        let mut mail = message();
        change(&mut mail);
        check_mail(&mail)
    };
    assert!(with(|m| m.to = vec!["nobody".into()]).is_err());
    assert!(with(|m| m.cc = vec!["a@b@c".into()]).is_err());
    assert!(with(|m| m.bcc = vec!["x".into()]).is_err());
    assert!(with(|m| m.bcc = vec!["a@x.io".into(); MAX_ADDRESSES + 1]).is_err());
    assert!(with(|m| m.subject = "a\u{1b}b".into()).is_err());
    assert!(with(|m| m.subject = "x".repeat(MAX_SUBJECT + 1)).is_err());
    assert!(with(|m| m.body = "x".repeat(MAX_BODY + 1)).is_err());
    assert!(with(|m| m.body = "a\nb".into()).is_err());
}
