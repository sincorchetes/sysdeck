//! What the panel asks of systemd. The panel only knows this trait, so the bus can be replaced
//! by a fake in the tests.

use futures_util::future::BoxFuture;
use sysdeck_core::{dbus::ZbusSystemd, security::Audit};
use tokio::sync::OnceCell;

pub trait Auditor: Send + Sync + 'static {
    /// How exposed each service of a manager is (the user's own when `user`), the most exposed
    /// first.
    fn audit(&self, user: bool) -> BoxFuture<'_, Result<Audit, String>>;
}

/// systemd on the system bus and the user's own on the session bus. The connections are made the
/// first time they are needed.
#[derive(Default)]
pub struct Bus {
    system: OnceCell<ZbusSystemd>,
    user: OnceCell<ZbusSystemd>,
}

impl Bus {
    async fn client(&self, user: bool) -> Result<&ZbusSystemd, String> {
        let connected = if user {
            self.user.get_or_try_init(ZbusSystemd::session).await
        } else {
            self.system.get_or_try_init(ZbusSystemd::system).await
        };
        connected.map_err(|e| e.to_string())
    }
}

impl Auditor for Bus {
    fn audit(&self, user: bool) -> BoxFuture<'_, Result<Audit, String>> {
        Box::pin(async move {
            let client = self.client(user).await?;
            client
                .audit_services(std::path::Path::new("/"))
                .await
                .map_err(|e| e.to_string())
        })
    }
}
