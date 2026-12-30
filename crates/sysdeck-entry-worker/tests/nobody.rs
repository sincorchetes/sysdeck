//! What the worker ends with when nobody logged in is what the supervisor takes for it.

#[test]
fn the_worker_and_the_supervisor_have_the_same_number_for_nobody_logged_in() {
    assert_eq!(
        i32::from(sysdeck_entry_worker::NOBODY_LOGGED_IN),
        sysdeck_entryd::NOBODY_LOGGED_IN
    );
    // Not one of the codes that mean something else: done, failed, or a wrong command line.
    assert!(![0, 1, 2].contains(&sysdeck_entry_worker::NOBODY_LOGGED_IN));
}

#[test]
fn the_worker_and_the_supervisor_have_the_same_number_for_a_session_that_failed_after_its_login() {
    assert_eq!(
        i32::from(sysdeck_entry_worker::LOGGED_IN_THEN_FAILED),
        sysdeck_entryd::LOGGED_IN_THEN_FAILED
    );
    assert!(
        ![0, 1, 2, sysdeck_entry_worker::NOBODY_LOGGED_IN]
            .contains(&sysdeck_entry_worker::LOGGED_IN_THEN_FAILED)
    );
}
