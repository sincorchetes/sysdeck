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

#[test]
fn a_sent_signal_is_noted_with_who_what_and_to_whom() {
    let line = record(Some(1000), "SIGTERM", 42, "sshd", &Ok(()));
    assert_eq!(line, "uid 1000 asked \"SIGTERM\" for pid 42 (sshd): sent");
}

#[test]
fn a_refused_one_is_noted_with_the_reason() {
    let refusal = Err(fdo::Error::AccessDenied("not authorized".into()));
    let line = record(None, "SIGKILL", 7, "?", &refusal);
    assert!(
        line.starts_with("uid unknown asked \"SIGKILL\" for pid 7 (?): refused: "),
        "{line}"
    );
    assert!(line.contains("not authorized"), "{line}");
}

#[test]
fn a_signal_name_cannot_start_a_line_of_its_own() {
    let line = record(Some(1), "SIGTERM\nuid 0 asked", 1, "x", &Ok(()));
    assert_eq!(line.lines().count(), 1, "{line}");
    assert!(line.contains("\\n"), "{line}");
}

#[test]
fn the_name_of_this_process_is_read_from_proc() {
    let name = comm_of(std::process::id());
    let expected = clean(&fs::read_to_string("/proc/self/comm").unwrap());
    assert_eq!(name, expected);
    assert!(!name.is_empty());
}

#[test]
fn the_name_of_a_process_that_does_not_exist_is_a_question_mark() {
    assert_eq!(comm_of(u32::MAX), "?");
}

#[test]
fn control_characters_are_dropped_from_a_name() {
    assert_eq!(clean("sh\nd\u{7}\tx\r"), "shdx");
    assert_eq!(clean("plain name"), "plain name");
}
