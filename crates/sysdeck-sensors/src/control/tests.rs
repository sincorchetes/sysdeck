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

#[test]
fn a_service_that_is_not_there_says_how_to_turn_it_on() {
    let typed = zbus::Error::FDO(Box::new(fdo::Error::ServiceUnknown("x".into())));
    assert!(describe(&typed).contains("services.sysdeckd.fans.enable"));
    let plain = method_error("org.freedesktop.DBus.Error.NameHasNoOwner", None);
    assert!(describe(&plain).contains("sysdeck-fand is not running"));
}

#[test]
fn the_reason_of_the_service_is_what_the_user_reads_or_else_the_name_of_the_error() {
    assert_eq!(
        describe(&method_error(
            "org.x.Error.NotSupported",
            Some("the machine is too hot")
        )),
        "the machine is too hot"
    );
    assert_eq!(
        describe(&method_error("org.x.Error.AccessDenied", None)),
        "AccessDenied"
    );
}
