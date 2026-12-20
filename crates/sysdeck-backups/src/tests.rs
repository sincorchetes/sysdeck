use super::*;
use rust_i18n::t;
use sysdeck_testutil::assert_same_keys;

#[test]
fn the_panel_is_named_and_titled() {
    let panel = panel();
    assert_eq!(panel.id(), ID);
    assert_eq!(t!("title", locale = "en-US"), "Backups");
    assert!(!t!("title", locale = "es-ES").contains("title"));
}

#[test]
fn the_catalogs_have_the_same_keys() {
    assert_same_keys(
        include_str!("../locales/en-US.yml"),
        include_str!("../locales/es-ES.yml"),
    );
}

#[test]
fn every_failure_says_something_in_both_languages() {
    use Failure::*;
    for failure in [
        Refused,
        Changed,
        Missing,
        Limit,
        NoSpace,
        Busy,
        Failed,
        Unavailable,
        Denied,
        TimedOut,
    ] {
        let key = format!("failure_{}", failure.key());
        for locale in ["en-US", "es-ES"] {
            let text = t!(key.as_str(), locale = locale);
            assert!(
                !text.contains(&key) && !text.is_empty(),
                "{key} in {locale}"
            );
        }
    }
}
