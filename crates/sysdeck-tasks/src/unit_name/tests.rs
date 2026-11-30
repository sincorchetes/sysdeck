use super::*;

#[test]
fn an_escaped_dash_is_a_dash() {
    assert_eq!(
        pretty("app-gnome\\x2dsession\\x2dmanager.slice"),
        "app-gnome-session-manager.slice"
    );
}

#[test]
fn every_escape_in_a_name_is_replaced() {
    assert_eq!(
        pretty("app-dbus\\x2d:1.1\\x2dorg.freedesktop.secrets.slice"),
        "app-dbus-:1.1-org.freedesktop.secrets.slice"
    );
    assert_eq!(pretty("a\\x20b\\x2fc"), "a b/c");
}

#[test]
fn a_name_with_nothing_escaped_is_as_it_was() {
    assert_eq!(pretty("sshd.service"), "sshd.service");
    assert_eq!(pretty(""), "");
    assert_eq!(pretty("a\\b"), "a\\b");
}

#[test]
fn upper_and_lower_case_digits_both_count() {
    assert_eq!(pretty("a\\x2Db"), "a-b");
    assert_eq!(pretty("a\\x2db"), "a-b");
}

#[test]
fn a_control_character_stays_escaped_so_it_cannot_reach_the_terminal() {
    assert_eq!(pretty("a\\x1b[2Jb"), "a\\x1b[2Jb");
    assert_eq!(pretty("a\\x00b"), "a\\x00b");
    assert_eq!(pretty("a\\x7fb"), "a\\x7fb");
}

#[test]
fn bytes_beyond_ascii_stay_escaped() {
    assert_eq!(pretty("a\\xc3\\xa9b"), "a\\xc3\\xa9b");
}

#[test]
fn an_escape_that_is_not_one_stays_visible() {
    assert_eq!(pretty("a\\xZZb"), "a\\xZZb");
    assert_eq!(pretty("a\\x2"), "a\\x2");
    assert_eq!(pretty("a\\x"), "a\\x");
    assert_eq!(pretty("\\x\\x2d"), "\\x-");
}

#[test]
fn a_multibyte_character_after_the_escape_does_not_panic() {
    assert_eq!(pretty("a\\xé"), "a\\xé");
    assert_eq!(pretty("a\\x2é"), "a\\x2é");
}
