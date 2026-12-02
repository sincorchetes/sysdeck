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
fn networkmanager_gives_a_reason_and_that_is_what_the_user_reads() {
    let error = method_error(
        "org.freedesktop.NetworkManager.PermissionDenied",
        Some("no"),
    );
    assert_eq!(describe(&error), "no");
}

#[test]
fn without_a_reason_the_name_of_the_error_is_what_is_left() {
    let named = method_error("org.freedesktop.NetworkManager.Failed", None);
    assert_eq!(describe(&named), "Failed");
    let empty = method_error("org.freedesktop.NetworkManager.Failed", Some(""));
    assert_eq!(describe(&empty), "Failed");
}

#[test]
fn any_other_error_keeps_its_own_message() {
    assert!(describe(&zbus::Error::Failure("odd".into())).contains("odd"));
}

#[test]
fn a_missing_service_means_virtual_interfaces_are_not_there() {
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
    assert!(matches!(got, Failure::Other(text) if text.contains("boom")));
    assert!(matches!(
        failure(&zbus::Error::Failure("odd".into())),
        Failure::Other(text) if text.contains("odd")
    ));
}

#[test]
fn only_paths_under_networkmanager_are_ever_called() {
    assert!(object("/org/freedesktop/NetworkManager/Devices/2").is_ok());
    assert!(object("/org/freedesktop/NetworkManagerX/Devices/2").is_err());
    assert!(object("/org/bluez/hci0").is_err());
    assert!(object("not a path").is_err());
}
