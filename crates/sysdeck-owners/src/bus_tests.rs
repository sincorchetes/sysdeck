use zbus::fdo::Error;

use super::*;

#[test]
fn what_is_said_of_a_connection_names_it_and_its_pid_when_it_is_known() {
    assert_eq!(account(":1.7", None, "x"), ":1.7 could not be told: x");
    assert_eq!(
        account(":1.7", Some(42), "x"),
        ":1.7 (pid 42) could not be told: x"
    );
}

#[test]
fn a_connection_that_went_from_the_bus_is_told_from_one_the_bus_hides() {
    assert_eq!(
        bus_cause(&Error::NameHasNoOwner("x".into())),
        "the connection had already gone from the bus"
    );
    assert_eq!(
        bus_cause(&Error::AccessDenied("x".into())),
        "the bus does not tell this program about it"
    );
    assert_eq!(
        bus_cause(&Error::Failed("x".into())),
        "the bus did not answer"
    );
}

#[test]
fn a_descriptor_that_cannot_be_opened_says_why() {
    assert_eq!(
        pidfd_cause(rustix::io::Errno::SRCH),
        "is gone (ENOENT or ESRCH)"
    );
    assert_eq!(
        pidfd_cause(rustix::io::Errno::PERM),
        "is not allowed to be read (EACCES or EPERM)"
    );
}

#[test]
fn only_a_program_the_probe_could_not_tell_is_said() {
    assert_eq!(
        said_of(":1.7", 42, &Err(Denied::Unknown)).as_deref(),
        Some(":1.7 (pid 42) could not be told: the probe could not tell which program it is")
    );
    assert_eq!(said_of(":1.7", 42, &Ok(())), None);
    assert_eq!(
        said_of(":1.7", 42, &Err(Denied::NotOwner("/x".into()))),
        None
    );
}
