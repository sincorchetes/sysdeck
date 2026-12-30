//! The removal of a package takes away every grant that root can give, not only some: a grant
//! left behind keeps its files given and comes back with the next install, without root's
//! `enable` (audit of 2026-12-30, S-07).

#![allow(clippy::expect_used)]

use sysdeck_grant::Grant;

const MAKEFILE: &str = include_str!("../../../packaging/Makefile");
const DEB: &str = include_str!("../../../packaging/deb/prerm");
const RPM: &str = include_str!("../../../packaging/rpm/sysdeck.spec");
const ARCH: &str = include_str!("../../../packaging/arch/sysdeck.install");

/// The names of the grants that the loop of a script runs `disable` for.
fn disabled_by(script: &str) -> Vec<&str> {
    let line = script
        .lines()
        .find(|line| line.trim_start().starts_with("for ") && line.contains(" groupd "))
        .expect("a loop over the grants");
    let names = line.split(" in ").nth(1).expect("a list after `in`");
    names.trim_end_matches("; do").split_whitespace().collect()
}

fn every_grant() -> Vec<&'static str> {
    Grant::ALL.iter().map(|grant| grant.name()).collect()
}

#[test]
fn the_makefile_installs_every_grant_of_the_tool() {
    let line = MAKEFILE
        .lines()
        .find(|line| line.starts_with("GRANTS ="))
        .expect("GRANTS in the Makefile");
    let names: Vec<_> = line["GRANTS =".len()..].split_whitespace().collect();
    assert_eq!(names, every_grant());
}

#[test]
fn every_package_takes_every_grant_away_when_it_is_removed() {
    for (package, script) in [("deb", DEB), ("rpm", RPM), ("arch", ARCH)] {
        assert_eq!(disabled_by(script), every_grant(), "{package}");
    }
}
