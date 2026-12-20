use std::collections::HashMap;

use super::*;
use sysdeck_core::backups::{
    BACKUPS_ERROR_PREFIX, BACKUPS_NAME, BACKUPS_PATH, BACKUPS_RESTORE_INTERFACE,
};

#[test]
fn the_proxy_and_the_service_are_talking_about_the_same_names() {
    assert_eq!(format!("{BACKUPS_ERROR_PREFIX}."), ERROR_PREFIX);
    assert_eq!(BACKUPS_NAME, "org.sysdeck.Backups1");
    assert_eq!(BACKUPS_PATH, "/org/sysdeck/Backups1");
    assert_eq!(BACKUPS_RESTORE_INTERFACE, "org.sysdeck.Backups1.Restore");
}

#[test]
fn each_word_of_the_service_is_its_failure() {
    for (word, failure) in [
        ("Refused", Failure::Refused),
        ("Changed", Failure::Changed),
        ("Missing", Failure::Missing),
        ("Limit", Failure::Limit),
        ("NoSpace", Failure::NoSpace),
        ("Busy", Failure::Busy),
        ("Failed", Failure::Failed),
        ("Unavailable", Failure::Unavailable),
        ("Somethingnew", Failure::Unavailable),
    ] {
        assert_eq!(
            failure_named(&format!("{ERROR_PREFIX}{word}")),
            failure,
            "{word}"
        );
    }
}

#[test]
fn what_the_bus_says_before_the_service_is_reached() {
    let name = |n: &str| failure_named(&format!("org.freedesktop.DBus.Error.{n}"));
    for denied in [
        "AccessDenied",
        "AuthFailed",
        "InteractiveAuthorizationRequired",
    ] {
        assert_eq!(name(denied), Failure::Denied, "{denied}");
    }
    assert_eq!(name("NoReply"), Failure::TimedOut);
    assert_eq!(name("Timeout"), Failure::TimedOut);
    assert_eq!(name("Failed"), Failure::Failed);
    assert_eq!(name("ServiceUnknown"), Failure::Unavailable);
    assert_eq!(name("NameHasNoOwner"), Failure::Unavailable);
    assert_eq!(failure_named("something.else"), Failure::Unavailable);
}

#[test]
fn an_error_that_is_not_an_answer_is_not_available_or_a_bad_reply() {
    assert_eq!(failure_of(zbus::Error::IncorrectType), Failure::Failed);
    assert_eq!(failure_of(zbus::Error::OutOfBounds), Failure::Failed);
    assert_eq!(
        failure_of(zbus::Error::InterfaceNotFound),
        Failure::Unavailable
    );
}

#[test]
fn the_counts_become_what_a_restore_says() {
    let counts: HashMap<String, u64> = [
        ("folders", 1),
        ("files", 2),
        ("bytes", 3),
        ("links_skipped", 4),
        ("specials_skipped", 5),
        ("special_bits_cleared", 6),
        ("world_write_cleared", 7),
        ("xattrs_dropped", 8),
        ("names_refused", 9),
        ("links", 100),
    ]
    .map(|(k, v)| (k.to_owned(), v))
    .into();
    let done = delivered(&counts, "/x".into());
    assert_eq!((done.folders, done.files, done.bytes), (1, 2, 3));
    assert_eq!(
        done.adjusted,
        4 + 5 + 6 + 7 + 8 + 9,
        "links that were restored are not adjusted"
    );
    assert_eq!(done.folder, "/x");
    assert_eq!(
        delivered(&HashMap::new(), String::new()),
        Delivered::default()
    );
}

#[test]
fn the_errors_that_the_bus_knows_come_as_variants_and_mean_the_same() {
    use zbus::fdo::Error;
    let say = |e: Error| failure_of(zbus::Error::FDO(Box::new(e)));
    assert_eq!(say(Error::AccessDenied("x".into())), Failure::Denied);
    assert_eq!(say(Error::AuthFailed("x".into())), Failure::Denied);
    assert_eq!(
        say(Error::InteractiveAuthorizationRequired("x".into())),
        Failure::Denied
    );
    assert_eq!(say(Error::NoReply("x".into())), Failure::TimedOut);
    assert_eq!(say(Error::Timeout("x".into())), Failure::TimedOut);
    assert_eq!(say(Error::TimedOut("x".into())), Failure::TimedOut);
    assert_eq!(say(Error::Failed("x".into())), Failure::Failed);
    assert_eq!(say(Error::InvalidArgs("x".into())), Failure::Failed);
    assert_eq!(say(Error::ServiceUnknown("x".into())), Failure::Unavailable);
    assert_eq!(say(Error::NameHasNoOwner("x".into())), Failure::Unavailable);
}
