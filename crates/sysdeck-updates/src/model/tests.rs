use super::*;
use crate::testing::{daemon, explained, package, update};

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
    assert_eq!(worst_restart(&updates), Restart::System);
    assert_eq!(worst_restart(&updates[..1]), Restart::Application);
    assert_eq!(worst_restart(&[]), Restart::None);
}

#[test]
fn a_system_is_declarative_when_the_distribution_is_nixos() {
    assert!(declarative(&daemon("nixos;26.05;x86_64")));
    assert!(declarative(&daemon("nixos")));
    for other in ["fedora;40;x86_64", "debian;12;amd64", "", "nixos-like;1;x"] {
        assert!(!declarative(&daemon(other)), "{other:?}");
    }
}

#[test]
fn a_plan_counts_what_would_change_once_for_each_package() {
    let packages = vec![
        package(Info::Downloading, "kernel"),
        package(Info::Updating, "kernel"),
        package(Info::Updating, "kernel"),
        package(Info::Updating, "bash"),
        package(Info::Installing, "libnew"),
        package(Info::Install, "libother"),
        package(Info::Removing, "oldlib"),
        package(Info::Obsolete, "ancient"),
        package(Info::Downgrading, "downer"),
        package(Info::Available, "ignored"),
        package(Info::Cleanup, "ignored"),
    ];
    let plan = Plan::of(&packages);
    assert_eq!(plan.updating, 2);
    assert_eq!(plan.installing, 2);
    assert_eq!(plan.downgrading, 1);
    assert_eq!(plan.removing, ["oldlib", "ancient"]);
    assert!(!plan.is_empty());
}

#[test]
fn a_plan_of_nothing_is_empty() {
    assert!(Plan::of(&[]).is_empty());
    assert!(Plan::of(&[package(Info::Downloading, "a")]).is_empty());
}
