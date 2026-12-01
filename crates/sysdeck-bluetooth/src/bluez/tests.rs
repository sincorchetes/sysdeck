use zbus::{message::Message, names::OwnedErrorName};

use super::*;

fn method_error(name: &str, message: Option<&str>) -> zbus::Error {
    let reply = Message::method_call("/", "Anything").build(&()).unwrap();
    zbus::Error::MethodError(
        OwnedErrorName::try_from(name).unwrap(),
        message.map(str::to_owned),
        reply,
    )
}

fn fdo_error(error: fdo::Error) -> zbus::Error {
    zbus::Error::FDO(Box::new(error))
}

#[test]
fn bluez_gives_a_reason_and_that_is_what_the_user_reads() {
    let error = method_error("org.bluez.Error.Failed", Some("Input/output error"));
    assert_eq!(describe(&error), "Input/output error");
}

#[test]
fn without_a_reason_the_name_of_the_error_is_what_is_left() {
    let named = method_error("org.bluez.Error.NotReady", None);
    assert_eq!(describe(&named), "NotReady");
    let empty = method_error("org.bluez.Error.AlreadyConnected", Some(""));
    assert_eq!(describe(&empty), "AlreadyConnected");
}

#[test]
fn any_other_error_keeps_its_own_message() {
    let error = zbus::Error::Failure("odd".into());
    assert!(describe(&error).contains("odd"));
}

#[test]
fn a_missing_service_means_bluetooth_is_not_there() {
    for e in [
        fdo::Error::ServiceUnknown("x".into()),
        fdo::Error::NameHasNoOwner("x".into()),
    ] {
        assert_eq!(failure(&fdo_error(e)), Failure::Unavailable);
    }
}

#[test]
fn anything_else_that_fails_keeps_its_message() {
    let got = failure(&fdo_error(fdo::Error::Failed("boom".into())));
    assert!(
        matches!(&got, Failure::Other(m) if m.contains("boom")),
        "{got:?}"
    );
    let got = failure(&zbus::Error::Failure("odd".into()));
    assert!(
        matches!(&got, Failure::Other(m) if m.contains("odd")),
        "{got:?}"
    );
}

#[test]
fn only_paths_under_bluez_are_ever_called() {
    assert!(object("/org/bluez/hci0").is_ok());
    assert!(object("/org/bluez/hci0/dev_AA_BB").is_ok());
    for bad in [
        "/org/freedesktop/systemd1",
        "/org/bluez",
        "/",
        "org/bluez/hci0",
        "",
        "/org/bluez//x",
    ] {
        assert!(object(bad).is_err(), "{bad:?}");
    }
}
