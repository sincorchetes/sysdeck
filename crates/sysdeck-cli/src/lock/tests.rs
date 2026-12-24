use super::git_revision;

const LOCK: &str = r#"
[[package]]
name = "other"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "sysdeck-compositor"
version = "0.1.0"
source = "git+https://github.com/sincorchetes/sysdeck-compositor?rev=1e8ebfa825c63cda61dd2436e6c04b330b438dee#1e8ebfa825c63cda61dd2436e6c04b330b438dee"
dependencies = [
 "aliasable",
]

[[package]]
name = "sysdeck-look"
version = "0.1.0"
"#;

#[test]
fn the_revision_of_a_package_from_git_is_what_follows_the_hash_sign() {
    assert_eq!(
        git_revision(LOCK, "sysdeck-compositor"),
        Some("1e8ebfa8".to_owned())
    );
}

#[test]
fn a_package_that_is_not_there_has_none() {
    assert_eq!(git_revision(LOCK, "missing"), None);
    assert_eq!(git_revision("", "sysdeck-compositor"), None);
}

#[test]
fn a_package_that_does_not_come_from_git_has_none() {
    assert_eq!(git_revision(LOCK, "other"), None);
    assert_eq!(git_revision(LOCK, "sysdeck-look"), None);
}

#[test]
fn the_source_of_the_next_package_is_not_taken_for_this_one() {
    let lock = "[[package]]\nname = \"a\"\nversion = \"1\"\n[[package]]\nname = \"b\"\nsource = \"git+https://x/y#abcdef0123\"\n";
    assert_eq!(git_revision(lock, "a"), None);
    assert_eq!(git_revision(lock, "b"), Some("abcdef01".to_owned()));
}

#[test]
fn a_source_without_a_hash_sign_or_with_a_strange_one_has_none() {
    let plain = "[[package]]\nname = \"a\"\nsource = \"git+https://x/y?rev=abc\"\n";
    assert_eq!(git_revision(plain, "a"), None);
    let strange = "[[package]]\nname = \"a\"\nsource = \"git+https://x/y#a b\"\n";
    assert_eq!(git_revision(strange, "a"), None);
}
