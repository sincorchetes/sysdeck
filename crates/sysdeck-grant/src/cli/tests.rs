#![allow(clippy::unwrap_used)]

use super::*;

fn read_line(list: &[&str]) -> (Result<Request, u8>, String, String) {
    let args: Vec<OsString> = list.iter().map(OsString::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let request = read(&args, &mut out, &mut err);
    (
        request,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn list_and_each_grant_of_each_verb_are_read() {
    assert_eq!(read_line(&["list"]).0.unwrap().verb, Verb::List);
    for grant in Grant::ALL {
        let enable = read_line(&["enable", grant.name()]).0.unwrap();
        assert_eq!(enable.verb, Verb::Enable(grant));
        assert!(enable.given.is_empty());
        let disable = read_line(&["disable", grant.name()]).0.unwrap();
        assert_eq!(disable.verb, Verb::Disable(grant));
    }
}

#[test]
fn a_name_that_is_not_on_the_list_is_refused_and_the_list_is_said() {
    for name in [
        "ufwd",
        "/etc/shadow",
        "../groupd",
        "groupd.conf",
        "GROUPD",
        "",
    ] {
        for action in ["enable", "disable"] {
            let (request, out, err) = read_line(&[action, name]);
            assert_eq!(request.unwrap_err(), USAGE, "{action} {name:?}");
            assert!(out.is_empty());
            assert!(
                err.contains("a grant is one of groupd, repod, netd, selinuxd, sysctld, logindd"),
                "{err}"
            );
            assert!(err.contains("Try 'sysdeck-grant --help'."), "{err}");
        }
    }
}

#[test]
fn a_verb_with_no_name_asks_for_one() {
    for action in ["enable", "disable"] {
        let (request, _, err) = read_line(&[action]);
        assert_eq!(request.unwrap_err(), USAGE);
        assert!(err.contains("say which grant: one of groupd, "), "{err}");
    }
}

#[test]
fn no_verb_an_unknown_one_or_too_many_words_end_with_two() {
    for line in [
        &[][..],
        &["status"],
        &["list", "groupd"],
        &["enable", "groupd", "repod"],
        &["groupd"],
        &["groupd", "enable"],
        &["list", "list"],
    ] {
        let (request, out, err) = read_line(line);
        assert_eq!(request.unwrap_err(), USAGE, "{line:?}");
        assert!(out.is_empty());
        assert!(
            err.starts_with("sysdeck-grant: give list, enable NAME or disable NAME\n"),
            "{err}"
        );
    }
}

#[test]
fn a_word_that_is_not_text_is_no_verb() {
    use std::os::unix::ffi::OsStringExt;
    let odd = OsString::from_vec(vec![b'l', 0xff]);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert!(read(&[odd], &mut out, &mut err).is_err());
}

#[test]
fn every_option_of_the_table_is_given_with_its_value_among_the_words() {
    for opt in OPTIONS {
        let flag = format!("--{}", opt.long);
        let request = read_line(&["enable", flag.as_str(), "/v", "netd"])
            .0
            .unwrap();
        assert_eq!(request.verb, Verb::Enable(Grant::Netd));
        assert_eq!(request.given, [(opt.long.to_owned(), "/v".to_owned())]);
    }
    assert_eq!(OPTIONS.len(), 4);
}

#[test]
fn an_option_without_its_value_or_an_unknown_one_ends_with_two() {
    for line in [&["list", "--grants"][..], &["list", "--root", "/x"]] {
        let (request, _, err) = read_line(line);
        assert_eq!(request.unwrap_err(), USAGE, "{line:?}");
        assert!(err.contains("Try 'sysdeck-grant --help'."), "{err}");
    }
}

#[test]
fn help_and_version_are_answered_and_end_with_zero() {
    let (request, out, err) = read_line(&["--help"]);
    assert_eq!(request.unwrap_err(), 0);
    assert!(err.is_empty());
    assert!(out.contains("Usage: sysdeck-grant list | enable NAME | disable NAME [OPTIONS]"));
    for word in ["--grants", "--tmpfiles-dir", "--systemd-tmpfiles", "groupd"] {
        assert!(out.contains(word), "{word}: {out}");
    }
    let (request, out, _) = read_line(&["--version"]);
    assert_eq!(request.unwrap_err(), 0);
    assert!(out.starts_with("sysdeck-grant "), "{out}");
}
