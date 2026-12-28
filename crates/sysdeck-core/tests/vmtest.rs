//! `packaging/vmtest` runs the packages in Debian and AlmaLinux under their policy (H6 of
//! `docs/design/security-audit.md`). It needs KVM, so it is run by hand; what can be held here,
//! with no machine, is that it stays whole: the checks that its entry point names are there, are
//! made as a check must be, and are the ones its README tells of.

use std::{fs, path::Path};

fn vmtest(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packaging/vmtest")
        .join(file);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The checks that `run.sh` runs for a distribution with no check named.
fn checks_of(distro: &str) -> Vec<String> {
    let entry = vmtest("run.sh");
    let line = entry
        .lines()
        .find(|line| line.starts_with(&format!("{distro})")))
        .unwrap_or_else(|| panic!("run.sh has no case for {distro}"));
    let (_, rest) = line
        .split_once("checks=\"")
        .expect("the case names its checks");
    let (names, _) = rest.split_once('"').unwrap();
    names.split_whitespace().map(str::to_owned).collect()
}

#[test]
fn each_distribution_has_checks_and_each_of_them_is_a_file() {
    for distro in ["debian", "almalinux"] {
        let checks = checks_of(distro);
        assert!(
            checks.contains(&"services".to_owned()),
            "{distro}: {checks:?}"
        );
        for check in checks {
            let _ = vmtest(&format!("checks/{check}.sh"));
        }
    }
}

#[test]
fn a_check_takes_what_they_share_and_ends_with_its_summary() {
    let mut all = checks_of("debian");
    all.extend(checks_of("almalinux"));
    for check in all {
        let script = vmtest(&format!("checks/{check}.sh"));
        let lines: Vec<&str> = script.lines().filter(|line| !line.is_empty()).collect();
        assert_eq!(lines.first(), Some(&"#!/bin/bash"), "{check}");
        assert!(
            lines.contains(&". /home/tester/lib.sh"),
            "{check} takes lib.sh"
        );
        assert_eq!(
            lines.last(),
            Some(&"summary"),
            "{check} ends with its summary"
        );
    }
}

#[test]
fn the_verdict_is_read_from_what_a_check_says() {
    let shared = vmtest("checks/lib.sh");
    for said in [
        "echo \"PASS: $*\"",
        "echo \"FAIL: $*\"",
        "echo \"== summary: $fails failed\"",
    ] {
        assert!(shared.contains(said), "lib.sh says {said}");
    }
    let entry = vmtest("run.sh");
    assert!(entry.contains("grep -q '^== summary: 0 failed'"));
    assert!(entry.contains("grep -q '^FAIL:'"));
}

#[test]
fn the_readme_tells_of_every_check_and_that_the_pipeline_does_not_run_it() {
    let readme = vmtest("README.md");
    let mut all = checks_of("debian");
    all.extend(checks_of("almalinux"));
    for check in all {
        assert!(
            readme.contains(&format!("| `{check}` |")),
            "the README has no row for {check}"
        );
    }
    assert!(readme.contains("It does not run in the pipeline"));
}

#[test]
fn the_machines_boot_from_an_overlay_and_the_images_are_checked_when_fetched() {
    let boot = vmtest("boot.sh");
    assert!(
        boot.contains("qemu-img create -q -f qcow2 -F qcow2 -b \"/images/$image\" overlay.qcow2"),
        "the image of a distribution is never written to"
    );
    let fetch = vmtest("fetch-images.sh");
    assert!(
        fetch.contains("--proto '=https'"),
        "the images come over TLS only"
    );
    assert!(
        fetch.contains("\"$tool\" -c sum"),
        "and are checked against their checksum"
    );
}
