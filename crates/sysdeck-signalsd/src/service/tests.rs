use super::*;

#[test]
fn a_gone_process_is_an_unknown_process_id_and_process_one_an_invalid_argument() {
    assert!(matches!(
        to_dbus_error(SignalError::Gone),
        fdo::Error::UnixProcessIdUnknown(_)
    ));
    assert!(matches!(
        to_dbus_error(SignalError::Protected),
        fdo::Error::InvalidArgs(_)
    ));
}

#[test]
fn the_other_failures_are_plain_failures_that_keep_their_reason() {
    for error in [
        SignalError::NotPermitted,
        SignalError::Failed("boom".into()),
    ] {
        let reason = error.to_string();
        let got = to_dbus_error(error);
        assert!(
            matches!(&got, fdo::Error::Failed(m) if *m == reason),
            "{got:?}"
        );
    }
}
