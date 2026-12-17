//! Whether the keyring of the session can keep a new password.

use zbus::Connection;

use super::NetworkManager;

impl NetworkManager {
    /// Lets it ask whether the keyring is open, to leave the password of a new VPN to it.
    pub fn with_session(mut self, session: Option<Connection>) -> Self {
        self.session = session;
        self
    }

    /// Whether the keyring is there and open. Asked without starting it.
    pub(super) async fn keyring_open(&self) -> bool {
        match &self.session {
            Some(session) => sysdeck_core::keyring::is_open(session).await,
            None => false,
        }
    }
}
