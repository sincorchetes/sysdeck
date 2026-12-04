use super::*;
use crate::testing::{explained, update};

#[test]
fn an_update_says_how_much_it_matters_whether_it_is_security_and_what_it_restarts() {
    let plain = update(Info::Bugfix, "a");
    assert_eq!(plain.urgency(), 4);
    assert!(!plain.is_security());
    assert_eq!(plain.restart(), Restart::None, "no detail, no restart");

    let security = update(Info::Security, "b");
    assert!(security.is_security());

    // A CVE makes it a security update even when PackageKit called it something milder.
    let cve = explained(Info::Normal, "c", Restart::Session, &["CVE-2026-1"]);
    assert!(cve.is_security());
    assert_eq!(cve.restart(), Restart::Session);
    assert!(!explained(Info::Normal, "d", Restart::None, &[]).is_security());
}

#[test]
fn the_most_urgent_come_first_and_the_same_urgency_by_name() {
    let mut updates = vec![
        update(Info::Normal, "zsh"),
        update(Info::Security, "openssl"),
        update(Info::Normal, "bash"),
        update(Info::Critical, "kernel"),
        update(Info::Low, "aaa"),
    ];
    sort(&mut updates);
    let names: Vec<&str> = updates.iter().map(|u| u.id().name()).collect();
    assert_eq!(names, ["kernel", "openssl", "bash", "zsh", "aaa"]);
}

#[test]
fn the_worst_restart_of_a_set_is_the_one_that_counts() {
    let updates = [
        explained(Info::Normal, "a", Restart::Application, &[]),
        explained(Info::Normal, "b", Restart::System, &[]),
        update(Info::Normal, "c"),
    ];
    assert_eq!(worst_restart(&updates).0, Restart::System);
    assert_eq!(worst_restart(&updates[..1]).0, Restart::Application);
    assert_eq!(worst_restart(&[]), (Restart::None, false));
}
