//! The packages build what `make install` installs. `make install` copies a binary for every service
//! (it fails if one is not built), and each package builds with its own list of `-p`: a crate that the
//! Makefile names and a package does not is a package that does not build. The header of the Makefile
//! is the list that was tried by hand.

const MAKEFILE: &str = include_str!("../../../packaging/Makefile");
const SPEC: &str = include_str!("../../../packaging/rpm/sysdeck.spec");
const DEB: &str = include_str!("../../../packaging/deb/make-deb.sh");
const ARCH: &str = include_str!("../../../packaging/arch/PKGBUILD");
const README: &str = include_str!("../../../packaging/README.md");

/// The crates after each `-p` of the lines that start with `#` and have one, up to `#   sudo`.
fn made_by_hand() -> Vec<String> {
    let header: Vec<&str> = MAKEFILE
        .lines()
        .take_while(|line| !line.contains("sudo make -C packaging install"))
        .filter(|line| line.contains("-p sysdeck"))
        .collect();
    let mut crates: Vec<String> = header
        .iter()
        .flat_map(|line| {
            line.split_whitespace()
                .collect::<Vec<_>>()
                .windows(2)
                .map(|pair| pair.to_vec())
                .collect::<Vec<_>>()
        })
        .filter(|pair| pair[0] == "-p")
        .map(|pair| pair[1].to_owned())
        .collect();
    crates.sort();
    crates.dedup();
    crates
}

fn builds(text: &str, name: &str) -> bool {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .windows(2)
        .any(|pair| pair[0] == "-p" && pair[1] == name)
}

#[test]
fn the_header_of_the_makefile_names_the_crates_of_the_services() {
    let crates = made_by_hand();
    assert!(crates.len() > 20, "{crates:?}");
    for name in [
        "sysdeckd",
        "sysdeck-backupd",
        "sysdeck-backup-guest-run",
        "sysdeck-zfsd",
    ] {
        assert!(crates.iter().any(|c| c == name), "{name}");
    }
}

#[test]
fn every_package_builds_every_crate_that_the_makefile_installs() {
    let crates = made_by_hand();
    for (package, text) in [
        ("rpm", SPEC),
        ("deb", DEB),
        ("arch", ARCH),
        ("readme", README),
    ] {
        let missing: Vec<&String> = crates.iter().filter(|name| !builds(text, name)).collect();
        assert!(missing.is_empty(), "{package} does not build {missing:?}");
    }
}
