use sysdeck_core::power_profile::Refusal;

use super::*;

#[test]
fn a_refusal_is_not_supported_and_a_failure_keeps_its_reason() {
    let refused = to_dbus_error(ApplyError::Refused(Refusal::NeedsMains));
    assert!(matches!(refused, fdo::Error::NotSupported(m) if m.contains("mains")));
    let failed = to_dbus_error(ApplyError::Failed("boom".into()));
    assert!(
        matches!(&failed, fdo::Error::Failed(m) if m == "boom"),
        "{failed:?}"
    );
}

#[test]
fn what_the_caller_gave_is_made_safe_for_the_journal() {
    assert_eq!(printable("balanced"), "balanced");
    assert_eq!(printable("a\u{1b}[2J\nb"), "a?[2J?b");
    assert_eq!(printable(&"x".repeat(100)).len(), 32);
}
