use super::*;

const LOGIN: &str = "USER_LOGIN pid=812 uid=0 auid=1000 ses=3 subj=unconfined msg='op=login id=1000 exe=\"/usr/sbin/sshd\" hostname=? addr=192.0.2.7 terminal=ssh res=success'";
const SUDO: &str = "USER_CMD pid=9 uid=1000 auid=1000 ses=3 msg='cwd=\"/home/a\" cmd=\"ls\" exe=\"/usr/bin/sudo\" terminal=pts/1 res=failed'";

#[test]
fn a_login_is_taken_apart() {
    let record = parse(5, LOGIN).unwrap();
    assert_eq!(record.kind, "USER_LOGIN");
    assert_eq!(record.outcome, Outcome::Success);
    assert_eq!(record.user, "1000");
    assert_eq!(record.what, "login /usr/sbin/sshd (192.0.2.7)");
    assert_eq!(record.time, 5);
}

#[test]
fn a_failed_sudo_says_so_and_what_was_asked() {
    let record = parse(0, SUDO).unwrap();
    assert_eq!(record.outcome, Outcome::Failed);
    assert_eq!(record.what, "ls");
}

#[test]
fn old_records_say_the_result_with_a_number() {
    assert_eq!(
        parse(0, "USER_AUTH res=1").unwrap().outcome,
        Outcome::Success
    );
    assert_eq!(
        parse(0, "USER_AUTH res=0").unwrap().outcome,
        Outcome::Failed
    );
}

#[test]
fn a_record_with_no_result_is_unsaid_and_a_missing_login_is_not_a_user() {
    let record = parse(
        0,
        "SERVICE_START pid=1 uid=0 auid=4294967295 msg='unit=cron'",
    )
    .unwrap();
    assert_eq!(record.outcome, Outcome::Unsaid);
    assert_eq!(record.user, "0");
}

#[test]
fn the_account_wins_over_the_numbers() {
    assert_eq!(
        parse(0, "USER_ACCT uid=0 auid=1000 acct=\"alice\" res=success")
            .unwrap()
            .user,
        "alice"
    );
}

#[test]
fn refusals_and_things_that_are_not_records_are_left_out() {
    for line in [
        "AVC apparmor=\"DENIED\" operation=\"open\"",
        "USER_AVC pid=1",
        "APPARMOR_DENIED x=1",
        "usb 1-1: new device",
        "lowercase pid=1",
        "",
    ] {
        assert_eq!(parse(0, line), None, "{line}");
    }
}

#[test]
fn what_a_program_can_put_in_a_command_cannot_act_on_the_terminal() {
    let record = parse(
        0,
        "USER_CMD cmd=\"\u{1b}[2J\" exe=\"/usr/bin/sudo\" res=success",
    )
    .unwrap();
    assert!(!record.message.contains('\u{1b}') && !record.what.contains('\u{1b}'));
}

#[test]
fn lines_and_values_are_cut() {
    let record = parse(
        0,
        &format!("USER_CMD exe=\"{}\" res=success", "x".repeat(3000)),
    )
    .unwrap();
    assert!(record.message.chars().count() <= MOST_LINE);
    assert!(record.what.chars().count() <= MOST_VALUE);
}
