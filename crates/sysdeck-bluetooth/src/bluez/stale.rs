//! A pairing BlueZ still has but the device has forgotten (or the other way round).

use rust_i18n::t;

use super::Bluez;

impl Bluez {
    /// BlueZ kept a bond the device no longer has: forgets it, so the next pairing starts
    /// clean, and says what to do. The sentence is the error shown to the user.
    pub(super) async fn drop_stale_bond(&self, device: &str) -> String {
        let removed = match adapter_of(device) {
            Some(adapter) => self.forget(adapter, device).await.is_ok(),
            None => false,
        };
        if removed {
            t!("pairing_stale_removed").into_owned()
        } else {
            t!("pairing_stale").into_owned()
        }
    }
}

/// BlueZ's wording when it holds a bond whose link key the device no longer accepts.
const KEY_MISSING: &str = "key-missing";

/// Whether BlueZ refused to pair because of an out-of-date bond with this device.
pub fn is_stale_bond(error: &zbus::Error) -> bool {
    matches!(
        error,
        zbus::Error::MethodError(_, Some(message), _) if message.contains(KEY_MISSING)
    )
}

/// The adapter a device hangs from: its object path without the last element.
pub fn adapter_of(device: &str) -> Option<&str> {
    device.rsplit_once('/').map(|(adapter, _)| adapter)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(message: Option<&str>) -> zbus::Error {
        let name = "org.bluez.Error.AuthenticationFailed".try_into().unwrap();
        let description = message.map(str::to_owned);
        let message = zbus::message::Message::method_call("/", "Pair")
            .build(&())
            .unwrap();
        zbus::Error::MethodError(name, description, message)
    }

    #[test]
    fn the_message_of_a_missing_key_is_a_stale_bond() {
        assert!(is_stale_bond(&refusal(Some("br-connection-key-missing"))));
    }

    #[test]
    fn other_refusals_are_not() {
        assert!(!is_stale_bond(&refusal(Some("Authentication Rejected"))));
        assert!(!is_stale_bond(&refusal(None)));
    }

    #[test]
    fn the_adapter_is_the_parent_of_the_device() {
        assert_eq!(
            adapter_of("/org/bluez/hci0/dev_AA_BB"),
            Some("/org/bluez/hci0")
        );
        assert_eq!(adapter_of("nothing"), None);
    }
}
