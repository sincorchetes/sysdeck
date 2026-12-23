//! Services that stay open on purpose, and why. The audit does not change their score: it says,
//! when one is looked at, that the exposure is known and where the reason is written.

/// The unit and the key of the catalogs that says why it is an exception.
const DOCUMENTED: [(&str, &str); 1] = [("sysdeck-entryd.service", "audit_exception_entryd")];

/// The key of the sentence that explains why `unit` is left open, if it is a documented exception.
pub fn why(unit: &str) -> Option<&'static str> {
    DOCUMENTED
        .iter()
        .find(|(name, _)| *name == unit)
        .map(|(_, key)| *key)
}

#[cfg(test)]
mod tests {
    use rust_i18n::t;

    use super::*;

    #[test]
    fn the_login_supervisor_is_an_exception_and_a_service_that_is_not_has_none() {
        assert_eq!(
            why("sysdeck-entryd.service"),
            Some("audit_exception_entryd")
        );
        assert_eq!(why("sysdeck-greeter.service"), None);
        assert_eq!(why("sysdeck-entryd.service.d"), None);
        assert_eq!(why(""), None);
    }

    #[test]
    fn every_exception_is_said_in_both_languages() {
        for (_, key) in DOCUMENTED {
            for locale in ["en-US", "es-ES"] {
                let text = t!(key, locale = locale);
                assert!(!text.contains(key), "{key} in {locale}");
                assert!(text.contains("login.md"), "{key} in {locale}");
            }
        }
    }
}
