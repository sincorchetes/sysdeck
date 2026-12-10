use super::*;
use sysdeck_testutil::assert_same_keys;

#[test]
fn every_word_is_in_every_language() {
    assert_same_keys(
        include_str!("../locales/en-US.yml"),
        include_str!("../locales/es-ES.yml"),
    );
}

#[test]
fn a_service_without_its_file_is_not_used() {
    let service = Service::new("sysdeck-lock-nobody-has-this").unwrap();
    assert!(!has_file(&service, &["/etc/pam.d", "/usr/lib/pam.d"]));
    let here = Service::new("Cargo.toml").unwrap();
    assert!(has_file(&here, &["/nowhere", env!("CARGO_MANIFEST_DIR")]));
}
