use super::*;

#[test]
fn a_request_that_was_done_is_noted_with_who_what_and_to_whom() {
    let line = record(Some(1000), "SIGTERM", 42, "sshd", &Ok(()));
    assert_eq!(line, "uid 1000 asked \"SIGTERM\" for pid 42 (sshd): done");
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
fn what_was_asked_cannot_start_a_line_of_its_own() {
    let line = record(Some(1), "SIGTERM\nuid 0 asked", 1, "x", &Ok(()));
    assert_eq!(line.lines().count(), 1, "{line}");
    assert!(line.contains("\\n"), "{line}");
}

#[test]
fn the_name_of_a_process_cannot_close_its_parentheses() {
    assert_eq!(name("x): refused\n"), "x?: refused");
    assert_eq!(name("(sd-pam)"), "?sd-pam?");
    assert_eq!(name("sshd"), "sshd");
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

#[test]
fn a_request_that_is_not_about_a_process_names_none() {
    let line = record(Some(1000), "set net.ipv4.ip_forward", 0, "", &Ok(()));
    assert_eq!(line, "uid 1000 asked \"set net.ipv4.ip_forward\": done");
    assert!(!line.contains("pid"), "{line}");
    let refusal = Err(fdo::Error::AccessDenied("not authorized".into()));
    let line = record(None, "set", 0, "", &refusal);
    assert!(
        line.starts_with("uid unknown asked \"set\": refused: "),
        "{line}"
    );
}

#[test]
fn a_request_about_a_process_still_names_it() {
    let line = record(Some(1000), "SIGTERM", 1, "init", &Ok(()));
    assert_eq!(line, "uid 1000 asked \"SIGTERM\" for pid 1 (init): done");
}

#[test]
fn what_was_asked_is_cut_at_the_bound_and_says_how_much_was_left_out() {
    let long = "x".repeat(MOST_CHARACTERS + 10_000_000);
    let line = record(Some(1000), &long, 0, "", &Ok(()));
    let kept = "x".repeat(MOST_CHARACTERS);
    assert_eq!(
        line,
        format!("uid 1000 asked \"{kept}\" (and 10000000 bytes more): done")
    );
}

#[test]
fn what_was_asked_up_to_the_bound_is_written_whole() {
    let exact = "y".repeat(MOST_CHARACTERS);
    let line = record(Some(1), &exact, 0, "", &Ok(()));
    assert_eq!(line, format!("uid 1 asked \"{exact}\": done"));
}

#[test]
fn the_bound_counts_characters_and_never_cuts_one_in_two() {
    let wide = "ñ".repeat(MOST_CHARACTERS + 1);
    let (kept, left) = cut(&wide, MOST_CHARACTERS);
    assert_eq!(kept.chars().count(), MOST_CHARACTERS);
    assert_eq!(left, "ñ".len());
}

#[test]
fn the_reason_of_a_refusal_is_cut_and_cannot_start_a_line_of_its_own() {
    let quoted = format!("bad name {}\nuid 0 asked", "z".repeat(2 * MOST_CHARACTERS));
    let refusal = Err(fdo::Error::InvalidArgs(quoted));
    let line = record(Some(1), "set", 0, "", &refusal);
    assert_eq!(line.lines().count(), 1, "{line}");
    assert!(line.ends_with(" bytes more)"), "{line}");
    assert!(line.len() < 4 * MOST_CHARACTERS, "{}", line.len());
}

#[test]
fn a_short_reason_is_written_as_it_was() {
    let refusal = Err(fdo::Error::AccessDenied("not authorized".into()));
    let line = record(Some(1), "set", 0, "", &refusal);
    assert!(line.ends_with("not authorized"), "{line}");
    assert!(!line.contains("more)"), "{line}");
}

#[test]
fn the_line_of_what_was_left_unwritten_says_who_and_how_many() {
    assert_eq!(
        left_unwritten(Some(1000), 6),
        "uid 1000: 6 more requests were refused and not written down, past 20 in 60 s"
    );
    assert!(left_unwritten(None, 1).starts_with("uid unknown: 1 more"));
}
