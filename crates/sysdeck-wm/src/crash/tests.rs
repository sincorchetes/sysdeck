use super::*;

#[test]
fn the_message_is_taken_from_a_str_or_a_string_and_otherwise_said_to_be_missing() {
    assert_eq!(message_of(&"plain"), "plain");
    assert_eq!(message_of(&String::from("formatted 3")), "formatted 3");
    assert_eq!(message_of(&42_u32), "(no message)");
}

#[test]
fn the_report_says_where_when_and_what_and_carries_the_path_of_the_code() {
    let text = report(
        "main",
        "src/state.rs:10:5",
        "index out of bounds",
        Duration::from_secs(95),
        &"frame 0: here",
    );
    let summary = crate::build_info::VERSION.summary();
    for expected in [
        "thread 'main'",
        "src/state.rs:10:5",
        "after 95 s",
        "index out of bounds",
        summary.as_str(),
        "login screen",
        "frame 0: here",
    ] {
        assert!(text.contains(expected), "{expected:?} in {text}");
    }
}

#[test]
fn a_report_of_an_unnamed_thread_and_no_place_still_reads() {
    let text = report(
        "(unnamed)",
        "an unknown place",
        "(no message)",
        Duration::ZERO,
        &"",
    );
    assert!(text.starts_with("sysdeck-wm: PANIC in thread '(unnamed)' at an unknown place"));
}

/// What the child of the test below does: install the hook and panic in a thread.
const CHILD: &str = "SYSDECK_CRASH_TEST_CHILD";

// The panic is the point of the test.
#[allow(clippy::panic)]
#[test]
fn a_panic_of_a_thread_is_reported_with_its_path_and_ends_the_process() {
    use std::os::unix::process::ExitStatusExt;
    use std::process::Command;

    if std::env::var_os(CHILD).is_some() {
        install();
        let _ = thread::Builder::new()
            .name("worker".into())
            .spawn(|| panic!("boom of the test"))
            .map(thread::JoinHandle::join);
        // Not reached: the hook ends the process.
        std::process::exit(0);
    }
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "crash::tests::a_panic_of_a_thread_is_reported_with_its_path_and_ends_the_process",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.signal(), Some(6), "aborted: {said}");
    assert!(said.contains("PANIC in thread 'worker'"), "{said}");
    assert!(said.contains("boom of the test"), "{said}");
    assert!(said.contains("path of the code"), "{said}");
}
