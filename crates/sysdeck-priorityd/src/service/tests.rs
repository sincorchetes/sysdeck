use super::*;

#[test]
fn a_gone_process_is_an_unknown_process_id() {
    assert!(matches!(
        to_dbus_error(PriorityError::Gone),
        fdo::Error::UnixProcessIdUnknown(_)
    ));
}

#[test]
fn the_other_failures_are_plain_failures_that_keep_their_reason() {
    for error in [
        PriorityError::NotPermitted,
        PriorityError::Denied,
        PriorityError::Failed("boom".into()),
    ] {
        let reason = error.to_string();
        let got = to_dbus_error(error);
        assert!(
            matches!(&got, fdo::Error::Failed(m) if *m == reason),
            "{got:?}"
        );
    }
}
