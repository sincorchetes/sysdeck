//! What is shipped checks its arithmetic: an overflow is an error, as it is in the builds the
//! tests run, and not a number that wraps (`docs/design/security-audit.md`, L11).

use std::fs;
use std::path::Path;

/// The lines of `[section]` of the manifest of the workspace, up to the next section.
fn section(header: &str) -> Vec<String> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let text = fs::read_to_string(manifest).unwrap();
    text.lines()
        .skip_while(|line| line.trim() != header)
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('['))
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

#[test]
fn the_release_build_checks_for_overflow() {
    let release = section("[profile.release]");
    assert!(
        release.contains(&"overflow-checks = true".to_owned()),
        "{release:?}"
    );
}

#[test]
fn a_panic_is_unwound_and_not_an_abort() {
    // `sysdeck-pam` catches a panic at the boundary with PAM and `sysdeck-import` one of a parser:
    // both need unwinding, which is the default and must stay.
    let release = section("[profile.release]");
    assert!(
        !release.iter().any(|line| line.starts_with("panic")),
        "{release:?}"
    );
}
