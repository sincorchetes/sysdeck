//! The PAM service the worker logs people in with (`sysdeck-entry`), as each distribution is
//! given it: root is refused before any password is looked at, so that a right password of root
//! and a wrong one get the same answer (docs/design/security-audit.md, M16).

use std::{fs, path::PathBuf};

const NO_ROOT: &str = "pam_succeed_if.so uid ne 0 quiet";

fn packaging(file: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(file);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The lines of a PAM file that are rules, each as its words: no comment, no empty line, and
/// without the `-` that lets a module be missing.
fn rules(text: &str) -> Vec<Vec<&str>> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.trim_start_matches('-').split_whitespace().collect())
        .collect()
}

/// Whether a rule is part of `auth`: a rule of that type, or the `@include` of Debian that
/// brings the common ones.
fn is_auth(rule: &[&str]) -> bool {
    rule.first() == Some(&"auth") || rule == ["@include", "common-auth"]
}

fn is_the_delay(rule: &[&str]) -> bool {
    rule.get(2)
        .is_some_and(|module| *module == "pam_faildelay.so")
}

#[test]
fn root_is_refused_before_any_password_is_looked_at_in_every_distribution() {
    for file in [
        "packaging/login/pam/sysdeck-entry.arch",
        "packaging/login/pam/sysdeck-entry.debian",
        "packaging/login/pam/sysdeck-entry.rhel",
    ] {
        let text = packaging(file);
        let rules = rules(&text);
        let auth: Vec<&Vec<&str>> = rules.iter().filter(|rule| is_auth(rule)).collect();
        assert!(auth.len() > 2, "{file}: {auth:?}");

        // The delay of a failure only says how long to wait; the first rule that decides
        // anything is the one that refuses root.
        let first = auth
            .iter()
            .find(|rule| !is_the_delay(rule))
            .unwrap_or_else(|| panic!("{file} has no rule of auth"));
        let expected: Vec<&str> = ["auth", "required"]
            .into_iter()
            .chain(NO_ROOT.split_whitespace())
            .collect();
        assert_eq!(**first, expected, "{file}");

        // Asked for, and waited for, as for anybody: not `requisite`, which would end at once.
        assert!(is_the_delay(auth[0]), "{file}: the delay comes first");
        let refusals = auth.iter().filter(|rule| ***rule == expected).count();
        assert_eq!(refusals, 1, "{file}");
    }
}

#[test]
fn root_is_refused_in_the_account_too() {
    for file in [
        "packaging/login/pam/sysdeck-entry.arch",
        "packaging/login/pam/sysdeck-entry.debian",
        "packaging/login/pam/sysdeck-entry.rhel",
    ] {
        let text = packaging(file);
        let expected: Vec<&str> = ["account", "required"]
            .into_iter()
            .chain(NO_ROOT.split_whitespace())
            .collect();
        assert!(rules(&text).contains(&expected), "{file}");
    }
}

/// The text of one rule of the NixOS module, from its name to the brace that closes it.
fn nixos_rule<'a>(module: &'a str, name: &str) -> &'a str {
    let from = module
        .find(name)
        .unwrap_or_else(|| panic!("{name} is not in the module"));
    let rest = &module[from..];
    let to = rest.find("};").expect("a rule that is closed");
    &rest[..to]
}

#[test]
fn the_nixos_module_refuses_root_before_every_rule_of_nixos() {
    let module = packaging("nix/login-module.nix");

    let auth = nixos_rule(&module, "rules.auth.sysdeck-no-root");
    assert!(auth.contains(r#"control = "required";"#), "{auth}");
    assert!(
        auth.contains(r#"args = [ "uid" "ne" "0" "quiet" ];"#),
        "{auth}"
    );
    let order: u32 = auth
        .split("order = ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .and_then(|number| number.trim().parse().ok())
        .unwrap_or_else(|| panic!("an order that is a number: {auth}"));
    // The rules of NixOS are numbered from 10100: below that, this one is read before any of
    // them, the ones that may say yes and end the stack included.
    assert!(order < 10_000, "{order}");

    let account = nixos_rule(&module, "rules.account.sysdeck-no-root");
    assert!(account.contains(r#"control = "required";"#), "{account}");
}
