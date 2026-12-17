use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use super::*;

const OPENSSH_10: &str = "\
mlkem768x25519-sha256
sntrup761x25519-sha512
sntrup761x25519-sha512@openssh.com
curve25519-sha256
curve25519-sha256@libssh.org
diffie-hellman-group14-sha256
";
const OPENSSH_8: &str = "curve25519-sha256\ndiffie-hellman-group14-sha256\necdh-sha2-nistp256\n";

fn supported(text: &str) -> Vec<String> {
    names(text)
}

#[test]
fn the_names_of_the_answer_are_read_and_bounded() {
    assert_eq!(names("a-b\n  c@d.e  \n\n"), ["a-b", "c@d.e"]);
    assert!(names("has space\nbad;name\n$(x)\n").is_empty());
    let long = "x".repeat(MAX_NAME + 1);
    assert!(names(&long).is_empty());
    assert_eq!(names(&"ok\n".repeat(MAX_NAMES + 20)).len(), MAX_NAMES);
}

#[test]
fn a_pattern_fits_as_ssh_reads_it() {
    assert!(fits("*mlkem*", "mlkem768x25519-sha256"));
    assert!(fits("curve25519-sha256", "curve25519-sha256"));
    assert!(fits("curve?5519-sha256", "curve25519-sha256"));
    assert!(fits("*", ""));
    assert!(!fits("mlkem*", "sntrup761x25519-sha512"));
    assert!(!fits("curve", "curve25519-sha256"));
    assert!(!fits("?", ""));
}

#[test]
fn an_openssh_that_has_none_says_missing_whatever_the_configuration() {
    assert_eq!(judge(&supported(OPENSSH_8), ""), Kex::Missing);
    assert_eq!(
        judge(&supported(OPENSSH_8), "KexAlgorithms curve25519-sha256"),
        Kex::Missing
    );
    assert_eq!(judge(&[], ""), Kex::Missing);
}

#[test]
fn with_no_configuration_the_ones_it_has_are_used() {
    let Kex::On(names) = judge(&supported(OPENSSH_10), "") else {
        panic!("post-quantum");
    };
    assert_eq!(names[0], "mlkem768x25519-sha256");
    assert_eq!(names.len(), 3);
    assert!(names.iter().all(|n| is_post_quantum(n)));
}

#[test]
fn a_list_that_leaves_none_turns_them_off_and_one_that_keeps_one_does_not() {
    let all = supported(OPENSSH_10);
    assert_eq!(judge(&all, "KexAlgorithms curve25519-sha256"), Kex::Off);
    assert_eq!(
        judge(
            &all,
            "kexalgorithms=curve25519-sha256,diffie-hellman-group14-sha256"
        ),
        Kex::Off
    );
    assert_eq!(
        judge(
            &all,
            "KexAlgorithms sntrup761x25519-sha512,curve25519-sha256"
        ),
        Kex::On(vec!["sntrup761x25519-sha512".into()])
    );
}

#[test]
fn a_minus_takes_from_the_default_a_plus_adds_and_a_caret_puts_first() {
    let all = supported(OPENSSH_10);
    assert_eq!(judge(&all, "KexAlgorithms -*mlkem*,*sntrup*"), Kex::Off);
    assert_eq!(
        judge(&all, "KexAlgorithms -*sntrup*"),
        Kex::On(vec!["mlkem768x25519-sha256".into()])
    );
    assert!(
        matches!(judge(&all, "KexAlgorithms +diffie-hellman-group1-sha1"), Kex::On(n) if n.len() == 3)
    );
    let Kex::On(first) = judge(&all, "KexAlgorithms ^sntrup761x25519-sha512@openssh.com") else {
        panic!("post-quantum");
    };
    assert_eq!(first[0], "sntrup761x25519-sha512@openssh.com");
    assert_eq!(first.len(), 3);
}

#[test]
fn only_what_holds_for_every_host_counts() {
    let all = supported(OPENSSH_10);
    let for_one_host = "Host work\n  KexAlgorithms curve25519-sha256\n";
    assert!(matches!(judge(&all, for_one_host), Kex::On(_)));
    let for_all = "Host *\n  KexAlgorithms curve25519-sha256\n";
    assert_eq!(judge(&all, for_all), Kex::Off);
    let before =
        "KexAlgorithms curve25519-sha256\nHost work\n  KexAlgorithms mlkem768x25519-sha256\n";
    assert_eq!(judge(&all, before), Kex::Off, "the first one holds");
    let matched = "Match host work\n  KexAlgorithms curve25519-sha256\n";
    assert!(matches!(judge(&all, matched), Kex::On(_)));
    let commented = "# KexAlgorithms curve25519-sha256\n";
    assert!(matches!(judge(&all, commented), Kex::On(_)));
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sysdeck-kex-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// An `ssh` that answers as `body` says.
fn fake_ssh(dir: &Path, body: &str) {
    let path = dir.join("ssh");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn what_ssh_answers_is_asked_with_the_arguments_of_the_query_and_nothing_else() {
    let dir = folder("answers");
    fake_ssh(
        &dir,
        "[ \"$1 $2\" = \"-Q kex\" ] && [ $# -eq 2 ] && printf 'mlkem768x25519-sha256\\ncurve25519-sha256\\n'",
    );
    assert_eq!(
        query(&[&dir]),
        Some(vec![
            "mlkem768x25519-sha256".to_owned(),
            "curve25519-sha256".to_owned()
        ])
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_environment_of_the_panel_is_not_given_to_ssh() {
    let dir = folder("environment");
    // `printenv` of a variable that is set here must find it unset there.
    fake_ssh(
        &dir,
        "[ -z \"$HOME$USER$SSH_AUTH_SOCK$XDG_RUNTIME_DIR\" ] && echo clean-kex",
    );
    assert_eq!(query(&[&dir]), Some(vec!["clean-kex".to_owned()]));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_ssh_that_fails_or_is_not_there_gives_nothing() {
    let dir = folder("fails");
    assert_eq!(query(&[&dir]), None, "no ssh in it");
    fake_ssh(&dir, "exit 1");
    assert_eq!(query(&[&dir]), None);
    let empty = folder("none");
    assert_eq!(query(&[&dir.join("nope"), &empty]), None);
    fs::remove_dir_all(dir).unwrap();
    fs::remove_dir_all(empty).unwrap();
}

#[test]
fn the_first_place_that_has_an_ssh_is_the_one_used() {
    let (first, second) = (folder("first"), folder("second"));
    fake_ssh(&first, "echo from-first");
    fake_ssh(&second, "echo from-second");
    assert_eq!(
        query(&[&first, &second]),
        Some(vec!["from-first".to_owned()])
    );
    fs::remove_dir_all(first).unwrap();
    fs::remove_dir_all(second).unwrap();
}

#[test]
fn the_output_is_bounded() {
    let dir = folder("long");
    fake_ssh(
        &dir,
        "i=0; while [ $i -lt 4000 ]; do echo kex-algorithm-number-$i; i=$((i+1)); done",
    );
    let found = query(&[&dir]).expect("an answer");
    assert_eq!(found.len(), MAX_NAMES, "all there is room for, and no more");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_state_of_a_machine_is_what_its_ssh_offers_less_what_the_configuration_of_the_user_leaves() {
    let bin = folder("check-bin");
    fake_ssh(
        &bin,
        "printf 'mlkem768x25519-sha256\\ncurve25519-sha256\\n'",
    );
    let home = folder("check-home");
    assert_eq!(
        check_in(&[&bin], &home),
        Kex::On(vec!["mlkem768x25519-sha256".into()]),
        "no configuration"
    );
    fs::create_dir_all(home.join(".ssh")).unwrap();
    fs::write(
        home.join(".ssh/config"),
        "KexAlgorithms curve25519-sha256\n",
    )
    .unwrap();
    assert_eq!(
        check_in(&[&bin], &home),
        Kex::Off,
        "a configuration that leaves none"
    );
    let nowhere = folder("check-nowhere");
    assert_eq!(check_in(&[&nowhere], &home), Kex::Unknown, "no ssh");
    fake_ssh(&bin, "printf 'curve25519-sha256\\n'");
    assert_eq!(
        check_in(&[&bin], &home),
        Kex::Missing,
        "an ssh that has none"
    );
    for dir in [bin, home, nowhere] {
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_configuration_that_is_too_long_is_read_only_as_far_as_the_bound() {
    let bin = folder("long-bin");
    fake_ssh(
        &bin,
        "printf 'sntrup761x25519-sha512\\ncurve25519-sha256\\n'",
    );
    let home = folder("long-home");
    fs::create_dir_all(home.join(".ssh")).unwrap();
    // The line that turns them off is after the bound, so it is not read.
    let filler = "# ".to_owned() + &"x".repeat(MAX_CONFIG as usize);
    fs::write(
        home.join(".ssh/config"),
        format!("{filler}\nKexAlgorithms curve25519-sha256\n"),
    )
    .unwrap();
    assert!(matches!(check_in(&[&bin], &home), Kex::On(_)));
    for dir in [bin, home] {
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_configuration_may_put_spaces_around_the_equal_sign() {
    let all = supported(OPENSSH_10);
    for line in [
        "KexAlgorithms = curve25519-sha256",
        "KexAlgorithms   curve25519-sha256",
        "KexAlgorithms=curve25519-sha256",
        "  kexalgorithms  =  curve25519-sha256  ",
    ] {
        assert_eq!(judge(&all, line), Kex::Off, "{line:?}");
    }
}

#[test]
fn a_configuration_that_is_long_but_within_the_bound_is_read_whole() {
    let bin = folder("within-bin");
    fake_ssh(
        &bin,
        "printf 'sntrup761x25519-sha512\\ncurve25519-sha256\\n'",
    );
    let home = folder("within-home");
    fs::create_dir_all(home.join(".ssh")).unwrap();
    let filler = "# ".to_owned() + &"x".repeat(20_000);
    fs::write(
        home.join(".ssh/config"),
        format!("{filler}\nKexAlgorithms curve25519-sha256\n"),
    )
    .unwrap();
    assert_eq!(check_in(&[&bin], &home), Kex::Off);
    // And one that is past the bound is not: its last line is never seen.
    let past = "# ".to_owned() + &"x".repeat(70_000);
    fs::write(
        home.join(".ssh/config"),
        format!("{past}\nKexAlgorithms curve25519-sha256\n"),
    )
    .unwrap();
    assert!(matches!(check_in(&[&bin], &home), Kex::On(_)));
    for dir in [bin, home] {
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn an_ssh_that_says_all_that_is_kept_and_then_fails_is_still_heard_and_one_that_fails_early_is_not()
{
    let dir = folder("exact");
    // Exactly what is kept, and then a failure: it was stopped by its own end, not by ours.
    // Only what the shell has in itself: with an empty environment it finds no `head`.
    fake_ssh(
        &dir,
        "i=0; while [ $i -lt 1024 ]; do printf 'aaaaaaaaaaaaaaaa'; i=$((i+1)); done; exit 1",
    );
    assert_eq!(
        query(&[&dir]),
        Some(vec![]),
        "all it said is kept, and nothing in it is a name"
    );
    // Less than that and a failure: it did not say what it had.
    fake_ssh(&dir, "echo mlkem768x25519-sha256; exit 1");
    assert_eq!(query(&[&dir]), None);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_configuration_of_many_lines_keeps_its_lines_and_one_that_is_not_utf8_is_read_as_far_as_it_goes()
 {
    let bin = folder("lines-bin");
    fake_ssh(
        &bin,
        "printf 'sntrup761x25519-sha512\\ncurve25519-sha256\\n'",
    );
    let home = folder("lines-home");
    fs::create_dir_all(home.join(".ssh")).unwrap();
    fs::write(home.join(".ssh/config"), "Host work\n  User me\n\nHost *\n  ServerAliveInterval 30\n  KexAlgorithms curve25519-sha256\n").unwrap();
    assert_eq!(check_in(&[&bin], &home), Kex::Off);
    let mut bytes = b"# \xff\xfe not utf eight\n".to_vec();
    bytes.extend_from_slice(b"KexAlgorithms curve25519-sha256\n");
    fs::write(home.join(".ssh/config"), bytes).unwrap();
    assert_eq!(check_in(&[&bin], &home), Kex::Off);
    for dir in [bin, home] {
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn the_value_after_an_equal_sign_with_spaces_is_the_value_and_not_the_sign() {
    let all = supported(OPENSSH_10);
    for line in [
        "KexAlgorithms = sntrup761x25519-sha512,curve25519-sha256",
        "KexAlgorithms  =  sntrup761x25519-sha512,curve25519-sha256",
        "KexAlgorithms=sntrup761x25519-sha512,curve25519-sha256",
    ] {
        assert_eq!(
            judge(&all, line),
            Kex::On(vec!["sntrup761x25519-sha512".into()]),
            "{line:?}"
        );
    }
}
