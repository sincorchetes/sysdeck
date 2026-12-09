use super::*;

const APPARMOR: &str = "audit: type=1400 audit(1796821580.123:12): apparmor=\"DENIED\" operation=\"open\" class=\"file\" profile=\"app-brave\" name=\"/etc/shadow\" pid=35124 comm=\"brave\" requested_mask=\"r\" denied_mask=\"r\"";
const AVC: &str = "type=AVC msg=audit(1700000000.123:99): avc:  denied  { read write } for  pid=1234 comm=\"httpd\" name=\"index.html\" dev=\"dm-0\" ino=1 scontext=system_u:system_r:httpd_t:s0 tcontext=unconfined_u:object_r:user_home_t:s0 tclass=file permissive=0";

#[test]
fn an_apparmor_denial_is_taken_apart() {
    let event = parse(5, APPARMOR).unwrap();
    assert_eq!(event.kind, Kind::Denied);
    assert_eq!(
        (
            event.subject.as_str(),
            event.action.as_str(),
            event.object.as_str()
        ),
        ("app-brave", "open", "/etc/shadow")
    );
    assert_eq!(
        (event.comm.as_str(), event.pid, event.time),
        ("brave", Some(35124), 5)
    );
}

#[test]
fn a_complain_mode_line_is_logged_not_denied() {
    let line = APPARMOR.replace("DENIED", "ALLOWED");
    assert_eq!(parse(0, &line).unwrap().kind, Kind::Logged);
}

#[test]
fn an_avc_denial_is_taken_apart() {
    let event = parse(1, AVC).unwrap();
    assert_eq!(event.kind, Kind::Denied);
    assert_eq!(event.subject, "system_u:system_r:httpd_t:s0");
    assert_eq!(event.action, "read,write file");
    assert_eq!(event.object, "index.html");
    assert_eq!((event.comm.as_str(), event.pid), ("httpd", Some(1234)));
}

#[test]
fn a_permissive_avc_is_logged_not_denied() {
    let line = AVC.replace("permissive=0", "permissive=1");
    assert_eq!(parse(0, &line).unwrap().kind, Kind::Logged);
}

#[test]
fn other_lines_are_not_events() {
    for line in [
        "usb 1-1: new device",
        "audit: type=1400 audit(1.1:1): apparmor=\"STATUS\" operation=\"profile_load\" profile=\"unconfined\" name=\"x\"",
        "type=AVC msg=audit(1.1:1): avc:  granted  { read } for pid=1 scontext=a tcontext=b tclass=file",
        "apparmor=\"DENIED\" class=\"file\"",
        "",
    ] {
        assert_eq!(parse(0, line), None, "{line}");
    }
}

#[test]
fn a_name_with_spaces_and_quotes_stays_in_one_piece() {
    let line =
        "apparmor=\"DENIED\" operation=\"open\" profile=\"p\" name=\"/home/a b/c\" comm=\"x y\"";
    let event = parse(0, line).unwrap();
    assert_eq!(
        (event.object.as_str(), event.comm.as_str()),
        ("/home/a b/c", "x y")
    );
}

#[test]
fn what_a_program_can_put_in_a_name_cannot_act_on_the_terminal() {
    let line = "apparmor=\"DENIED\" operation=\"open\" profile=\"p\" name=\"/tmp/\u{1b}[2J\"";
    let event = parse(0, line).unwrap();
    assert!(!event.object.contains('\u{1b}') && !event.message.contains('\u{1b}'));
}

#[test]
fn values_and_lines_are_cut() {
    let line = format!(
        "apparmor=\"DENIED\" operation=\"open\" profile=\"p\" name=\"{}\"",
        "x".repeat(2000)
    );
    let event = parse(0, &line).unwrap();
    assert!(event.message.chars().count() <= MOST_LINE);
    assert!(event.object.chars().count() <= MOST_VALUE);
}

#[test]
fn an_unclosed_quote_does_not_loop_or_panic() {
    assert_eq!(parse(0, "apparmor=\"DENIED operation=\"open"), None);
    assert!(fields("a=\"b").len() == 1 && fields("=").len() == 1 && fields("   ").is_empty());
}

#[test]
fn the_same_refusal_written_twice_is_one() {
    let first = parse(1_000_000, APPARMOR).unwrap();
    let twin = parse(
        1_000_300,
        &format!("AVC {}", &APPARMOR[APPARMOR.find("apparmor=").unwrap()..]),
    )
    .unwrap();
    assert!(repeats(&first, &twin));
    let later = parse(9_000_000, APPARMOR).unwrap();
    assert!(
        !repeats(&first, &later),
        "a second one, a while after, is another"
    );
    let other = parse(1_000_300, &APPARMOR.replace("/etc/shadow", "/etc/passwd")).unwrap();
    assert!(!repeats(&first, &other));
}
