//! What an error of the bus or of libvirt-dbus is in the terms of the contract, so that a
//! refusal looks the same here and through the RPC client.

use sysdeck_libvirt::{HvError, Unavailable};

const FDO: &str = "org.freedesktop.DBus.Error.";
const LIBVIRT: &str = "org.libvirt.Error";

/// `name` is the name of the D-Bus error, `message` its text (untrusted).
pub fn map(name: &str, message: &str) -> HvError {
    if let Some(kind) = name.strip_prefix(FDO) {
        return match kind {
            "ServiceUnknown" | "NameHasNoOwner" => HvError::Unavailable(Unavailable::NotInstalled),
            "NoReply" | "TimedOut" => HvError::TimedOut,
            "Disconnected" | "IOError" => HvError::Unavailable(Unavailable::NotRunning),
            "AccessDenied" | "AuthFailed" => HvError::Denied,
            other if other.starts_with("Spawn.") => HvError::Unavailable(Unavailable::NotRunning),
            _ => HvError::failed(&format!("{name}: {message}")),
        };
    }
    if name == "org.freedesktop.PolicyKit1.Error.NotAuthorized" {
        return HvError::Denied;
    }
    if name == LIBVIRT {
        let lower = message.to_lowercase();
        if lower.contains("not found") {
            return HvError::NotFound;
        }
        if lower.contains("access denied") || lower.contains("not authorized") {
            return HvError::Denied;
        }
    }
    HvError::failed(&format!("{name}: {message}"))
}

/// The same for the error of the library.
pub fn from_zbus(error: &zbus::Error) -> HvError {
    use zbus::DBusError;
    match error {
        zbus::Error::MethodError(name, message, _) => {
            map(name.as_str(), message.as_deref().unwrap_or_default())
        }
        zbus::Error::FDO(e) => map(e.name().as_str(), e.description().unwrap_or_default()),
        zbus::Error::InputOutput(_) => HvError::Unavailable(Unavailable::NotRunning),
        other => HvError::failed(&other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fdo(kind: &str) -> String {
        format!("org.freedesktop.DBus.Error.{kind}")
    }

    #[test]
    fn no_service_is_not_installed() {
        for kind in ["ServiceUnknown", "NameHasNoOwner"] {
            assert_eq!(
                map(&fdo(kind), ""),
                HvError::Unavailable(Unavailable::NotInstalled)
            );
        }
    }

    #[test]
    fn a_service_that_does_not_answer_is_not_running() {
        for kind in ["Disconnected", "IOError", "Spawn.ChildExited"] {
            assert_eq!(
                map(&fdo(kind), ""),
                HvError::Unavailable(Unavailable::NotRunning),
                "{kind}"
            );
        }
    }

    #[test]
    fn a_service_that_is_slow_is_timed_out_and_not_gone() {
        for kind in ["NoReply", "TimedOut"] {
            assert_eq!(map(&fdo(kind), ""), HvError::TimedOut, "{kind}");
        }
    }

    #[test]
    fn refusals_are_denied() {
        assert_eq!(map(&fdo("AccessDenied"), ""), HvError::Denied);
        assert_eq!(map(&fdo("AuthFailed"), ""), HvError::Denied);
        assert_eq!(
            map("org.freedesktop.PolicyKit1.Error.NotAuthorized", ""),
            HvError::Denied
        );
        assert_eq!(
            map("org.libvirt.Error", "access denied: nope"),
            HvError::Denied
        );
        assert_eq!(
            map("org.libvirt.Error", "authentication failed: not authorized"),
            HvError::Denied
        );
    }

    #[test]
    fn a_missing_domain_is_not_found_only_from_libvirt() {
        assert_eq!(
            map(
                "org.libvirt.Error",
                "Domain not found: no domain with matching uuid"
            ),
            HvError::NotFound
        );
        assert!(matches!(
            map("org.other.Error", "Domain not found"),
            HvError::Failed(_)
        ));
    }

    #[test]
    fn anything_else_is_a_sanitized_failure_with_its_name() {
        let HvError::Failed(text) = map("org.libvirt.Error", "boom\u{1b}[31m") else {
            unreachable!("a Failed was expected")
        };
        assert!(text.as_str().starts_with("org.libvirt.Error: boom"));
        assert!(!text.as_str().contains('\u{1b}'));
        assert!(matches!(map(&fdo("Whatever"), "x"), HvError::Failed(_)));
    }
}
